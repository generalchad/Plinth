//! Shared per-monitor blurred wallpaper cache for Mica backdrops (ROADMAP D34).
//!
//! Reads each monitor's wallpaper and placement via `IDesktopWallpaper`, bakes
//! a 1/4-resolution Gaussian-blurred premultiplied BGRA pixel buffer once per
//! wallpaper or display change using WIC scaling and a 3-pass separable O(1)
//! sliding-window blur, and keeps zero persistent COM objects in the cache so
//! background pre-warming and render targets share it without spinning up a
//! Direct3D device. The same bake gives the wallpaper's color (D37).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use plinth_core::geometry::{Point, Rect};
use plinth_core::theme::Color;
use windows::Win32::Foundation::{GENERIC_READ, POINT};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeLinear, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper,
    IDesktopWallpaper,
};
use windows::core::{PCWSTR, PWSTR};

use crate::error::PlatformError;
use crate::render::wallpaper::{
    WALLPAPER_SCALE, WallpaperDraw, WallpaperPosition, average_color, average_color_under,
    baked_size, colorref_to_color, compute_placement, virtual_screen_rect,
};
use crate::win32::system::{monitor_rect_at, transparency_enabled};

/// Gaussian blur standard deviation in 1/4-resolution pixels at 96 DPI
/// (equivalent to 60 px full-res blur for smooth Mica color diffusion).
const MICA_BLUR_RADIUS_QUARTER: f32 = 15.0;

/// One monitor's baked 1/4-resolution blurred wallpaper buffer.
pub(crate) struct BakedMonitor {
    pub(crate) rect: Rect,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<u8>,
}

/// CPU-backed snapshot of all monitor wallpaper buffers at `generation`.
pub(crate) struct WallpaperCache {
    pub(crate) generation: u64,
    pub(crate) bg_color: Color,
    pub(crate) monitors: Vec<BakedMonitor>,
    /// Each monitor's average color, without one whose picture could not be
    /// read.
    colors: Vec<(Rect, Color)>,
}

impl WallpaperCache {
    fn color_at(&self, point: Point) -> Option<Color> {
        self.colors
            .iter()
            .find(|(monitor, _)| monitor.contains(point))
            .map(|(_, color)| *color)
    }

    /// The average color under `rect` on the monitor at `point`, or of that
    /// whole monitor when it has one color or `rect` is off it.
    fn color_under(&self, point: Point, rect: Rect) -> Option<Color> {
        self.monitors
            .iter()
            .find(|baked| baked.rect.contains(point))
            .and_then(|baked| average_color_under(&baked.pixels, baked.width, baked.rect, rect))
            .or_else(|| self.color_at(point))
    }
}

// Process state: thread-safe CPU-only blurred wallpaper buffers and generation
// counter so a background thread can pre-warm the cache at startup while UI
// paints and snapshot captures read it lock-lightly.
static GENERATION: AtomicU64 = AtomicU64::new(1);
static CACHE: Mutex<Option<Arc<WallpaperCache>>> = Mutex::new(None);
static PREWARMING: AtomicBool = AtomicBool::new(false);

fn cached() -> Option<Arc<WallpaperCache>> {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Returns the cached wallpaper buffers when Windows' Transparency effects are
/// enabled, baking them lazily once per wallpaper or display change.
pub(crate) fn snapshot() -> Option<Arc<WallpaperCache>> {
    if transparency_enabled() == Some(false) {
        return None;
    }
    current()
}

/// Warms the blurred wallpaper cache on a background STA thread when not yet
/// populated, so the first Magic lamp fold or hide never stalls on wallpaper
/// decoding.
pub(crate) fn prewarm() {
    if transparency_enabled() == Some(false) || cached().is_some() {
        return;
    }
    if PREWARMING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("plinth-wallpaper".into())
        .spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(150));
            if cached().is_none() {
                // SAFETY: enters an STA on this short-lived worker for WIC and
                // `IDesktopWallpaper`, balanced by `CoUninitialize` before exit.
                let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                let _ = current();
                if com.is_ok() {
                    // SAFETY: every COM interface created in `current` was dropped.
                    unsafe { CoUninitialize() };
                }
            }
            PREWARMING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        PREWARMING.store(false, Ordering::Release);
    }
}

/// The average color of the wallpaper on the monitor nearest `point`, the
/// desktop's background color where it has no picture, or `None` when Windows
/// does not say. It does not depend on Transparency effects, which are about
/// seeing through a window. The first call after a wallpaper or display change
/// reads the pictures.
pub fn wallpaper_color_at(point: Point) -> Option<Color> {
    current()?.color_at(monitor_rect_at(point).center())
}

/// `wallpaper_color_at` for only the part of that monitor's wallpaper under
/// `rect`, blurred as Mica's is.
pub fn wallpaper_color_under(rect: Rect) -> Option<Color> {
    let monitor = monitor_rect_at(rect.center()).center();
    current()?.color_under(monitor, rect)
}

fn current() -> Option<Arc<WallpaperCache>> {
    snapshot_with(read_wallpaper).unwrap_or_else(|error| {
        tracing::debug!(%error, "could not read the wallpaper");
        None
    })
}

fn snapshot_with(
    read: impl FnOnce() -> Result<WallpaperSource, PlatformError>,
) -> Result<Option<Arc<WallpaperCache>>, PlatformError> {
    if let Some(existing) = cached() {
        return Ok(Some(existing));
    }
    let generation = GENERATION.load(Ordering::Acquire);
    let source = read();
    // The shell can pump WM_PAINT during the read, or a background prewarm can
    // finish meanwhile. Reuse an existing bake of the current generation and
    // never publish a snapshot invalidated during the call.
    if let Some(existing) = cached()
        && existing.generation == generation
    {
        return Ok(Some(existing));
    }
    if generation != GENERATION.load(Ordering::Acquire) {
        return Ok(None);
    }
    let baked = Arc::new(bake_all(source?, generation)?);
    let mut slot = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if generation != GENERATION.load(Ordering::Acquire) {
        return Ok(None);
    }
    if let Some(existing) = slot.as_ref()
        && existing.generation == generation
    {
        return Ok(Some(existing.clone()));
    }
    *slot = Some(baked.clone());
    Ok(Some(baked))
}

/// Drops the cached wallpaper buffers and advances the generation so the next
/// Mica paint reloads them from Windows.
pub(crate) fn invalidate() {
    let mut slot = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    *slot = None;
    let _ = GENERATION.fetch_update(Ordering::AcqRel, Ordering::Acquire, |g| {
        Some(g.wrapping_add(1).max(1))
    });
}

struct WallpaperSource {
    position: WallpaperPosition,
    bg_color: Color,
    monitors: Vec<(Rect, u32, String)>,
}

fn read_wallpaper() -> Result<WallpaperSource, PlatformError> {
    // SAFETY: `IDesktopWallpaper` and `GetDpiForMonitor` run on an STA thread;
    // every returned `PWSTR` is freed immediately via `take_pwstr`.
    unsafe {
        let dw: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let position = match dw.GetPosition().unwrap_or(DWPOS_FILL) {
            DWPOS_CENTER => WallpaperPosition::Center,
            DWPOS_TILE => WallpaperPosition::Tile,
            DWPOS_STRETCH => WallpaperPosition::Stretch,
            DWPOS_FIT => WallpaperPosition::Fit,
            DWPOS_SPAN => WallpaperPosition::Span,
            _ => WallpaperPosition::Fill,
        };
        let bg = dw.GetBackgroundColor().map(|c| c.0).unwrap_or(0);
        let mut raw = Vec::new();
        for index in 0..dw.GetMonitorDevicePathCount().unwrap_or(0) {
            let Ok(id_ptr) = dw.GetMonitorDevicePathAt(index) else {
                continue;
            };
            let id_wide: Vec<u16> = take_pwstr(id_ptr).encode_utf16().chain(Some(0)).collect();
            let Ok(r) = dw.GetMonitorRECT(PCWSTR(id_wide.as_ptr())) else {
                continue;
            };
            let rect = Rect::new(
                r.left,
                r.top,
                (r.right - r.left).max(0),
                (r.bottom - r.top).max(0),
            );
            if rect.is_empty() {
                continue;
            }
            let path = dw
                .GetWallpaper(PCWSTR(id_wide.as_ptr()))
                .map(take_pwstr)
                .unwrap_or_default();
            let mut x = 0;
            let mut y = 0;
            let mon = MonitorFromPoint(
                POINT {
                    x: rect.x + rect.width / 2,
                    y: rect.y + rect.height / 2,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() && x != 0
            {
                x
            } else {
                96
            };
            raw.push((rect, dpi, path));
        }
        Ok(WallpaperSource {
            position,
            bg_color: colorref_to_color(bg),
            monitors: raw,
        })
    }
}

fn bake_all(source: WallpaperSource, generation: u64) -> Result<WallpaperCache, PlatformError> {
    let WallpaperSource {
        position,
        bg_color,
        monitors: raw,
    } = source;
    let has_image = raw.iter().any(|(_, _, path)| !path.is_empty());
    if !has_image {
        return Ok(WallpaperCache {
            generation,
            bg_color,
            monitors: Vec::new(),
            colors: raw.iter().map(|(rect, ..)| (*rect, bg_color)).collect(),
        });
    }

    let rects: Vec<Rect> = raw.iter().map(|(rect, ..)| *rect).collect();
    let vscreen = virtual_screen_rect(&rects);
    // SAFETY: COM is initialized on this STA thread; `wic` is dropped before
    // `bake_all` returns.
    let wic: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };

    let target = BakeTarget {
        wic: &wic,
        position,
        bg: bg_color,
        vscreen,
    };
    let mut monitors = Vec::new();
    let mut colors = Vec::new();
    for (rect, dpi, path) in raw {
        if path.is_empty() {
            colors.push((rect, bg_color));
            continue;
        }
        match bake_monitor(&target, &path, rect, dpi) {
            Ok(baked) => {
                colors.extend(average_color(&baked.pixels).map(|color| (rect, color)));
                monitors.push(baked);
            }
            Err(error) => {
                tracing::debug!(%error, path, "failed to bake wallpaper blur for monitor");
            }
        }
    }

    Ok(WallpaperCache {
        generation,
        bg_color,
        monitors,
        colors,
    })
}

struct BakeTarget<'a> {
    wic: &'a IWICImagingFactory,
    position: WallpaperPosition,
    bg: Color,
    vscreen: Rect,
}

fn bake_monitor(
    target: &BakeTarget<'_>,
    path: &str,
    monitor: Rect,
    dpi: u32,
) -> Result<BakedMonitor, PlatformError> {
    let BakeTarget {
        wic,
        position,
        bg,
        vscreen,
    } = *target;
    let (bw, bh) = baked_size(monitor);
    let (w, h) = (bw as usize, bh as usize);
    let mut pixels = vec![0u8; w * h * 4];
    for px in pixels.as_chunks_mut::<4>().0 {
        *px = [bg.b, bg.g, bg.r, 255];
    }

    let wide_path: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let inv_scale = 1.0 / WALLPAPER_SCALE as f32;

    // SAFETY: `wic` and all WIC pipeline objects live on this STA thread and
    // drop before `bake_monitor` returns.
    unsafe {
        let decoder = wic.CreateDecoderFromFilename(
            PCWSTR(wide_path.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut iw, mut ih) = (0u32, 0u32);
        frame.GetSize(&mut iw, &mut ih)?;

        match compute_placement(position, (iw, ih), monitor, vscreen) {
            WallpaperDraw::Single(r) => {
                let x0 = (r[0] * inv_scale).round() as i32;
                let y0 = (r[1] * inv_scale).round() as i32;
                let x1 = (r[2] * inv_scale).round() as i32;
                let y1 = (r[3] * inv_scale).round() as i32;
                let sw = (x1 - x0).max(1) as u32;
                let sh = (y1 - y0).max(1) as u32;
                let cx0 = x0.max(0);
                let cy0 = y0.max(0);
                let cx1 = x1.min(bw as i32);
                let cy1 = y1.min(bh as i32);
                if cx1 > cx0 && cy1 > cy0 {
                    let crop_w = (cx1 - cx0) as u32;
                    let crop_h = (cy1 - cy0) as u32;
                    let scaler = wic.CreateBitmapScaler()?;
                    scaler.Initialize(&frame, sw, sh, WICBitmapInterpolationModeLinear)?;
                    let converter = wic.CreateFormatConverter()?;
                    converter.Initialize(
                        &scaler,
                        &GUID_WICPixelFormat32bppPBGRA,
                        WICBitmapDitherTypeNone,
                        None,
                        0.0,
                        WICBitmapPaletteTypeMedianCut,
                    )?;
                    let wic_rect = WICRect {
                        X: cx0 - x0,
                        Y: cy0 - y0,
                        Width: crop_w as i32,
                        Height: crop_h as i32,
                    };
                    let mut patch = vec![0u8; (crop_w as usize) * (crop_h as usize) * 4];
                    converter.CopyPixels(&wic_rect, crop_w * 4, &mut patch)?;
                    let cw = crop_w as usize;
                    for row in 0..crop_h as usize {
                        let dst_y = cy0 as usize + row;
                        let dst_off = (dst_y * w + cx0 as usize) * 4;
                        let src_off = row * cw * 4;
                        blend_over_opaque(
                            &mut pixels[dst_off..dst_off + cw * 4],
                            &patch[src_off..src_off + cw * 4],
                        );
                    }
                }
            }
            WallpaperDraw::Tiled { offset_x, offset_y } => {
                let tw = ((iw as f32 * inv_scale).round() as i32).max(1) as u32;
                let th = ((ih as f32 * inv_scale).round() as i32).max(1) as u32;
                let scaler = wic.CreateBitmapScaler()?;
                scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeLinear)?;
                let converter = wic.CreateFormatConverter()?;
                converter.Initialize(
                    &scaler,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )?;
                let mut tile = vec![0u8; (tw as usize) * (th as usize) * 4];
                converter.CopyPixels(std::ptr::null(), tw * 4, &mut tile)?;
                let ox = (offset_x * inv_scale).round() as i32;
                let oy = (offset_y * inv_scale).round() as i32;
                for y in 0..h {
                    let ty = (y as i32 - oy).rem_euclid(th as i32) as usize;
                    for x in 0..w {
                        let tx = (x as i32 - ox).rem_euclid(tw as i32) as usize;
                        let s_off = (ty * tw as usize + tx) * 4;
                        let d_off = (y * w + x) * 4;
                        blend_over_opaque(&mut pixels[d_off..d_off + 4], &tile[s_off..s_off + 4]);
                    }
                }
            }
        }
    }

    let sigma = MICA_BLUR_RADIUS_QUARTER * (dpi as f32 / 96.0);
    blur_gaussian_opaque(&mut pixels, w, h, sigma);

    Ok(BakedMonitor {
        rect: monitor,
        width: bw,
        height: bh,
        pixels,
    })
}

/// Blends premultiplied BGRA `src` over opaque `dst`, leaving `dst` opaque.
#[inline]
fn blend_over_opaque(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<4>().0)
    {
        let a = s[3];
        if a == 255 {
            *d = *s;
        } else if a > 0 {
            let inv = 255 - u32::from(a);
            d[0] = s[0].saturating_add(((u32::from(d[0]) * inv + 127) / 255) as u8);
            d[1] = s[1].saturating_add(((u32::from(d[1]) * inv + 127) / 255) as u8);
            d[2] = s[2].saturating_add(((u32::from(d[2]) * inv + 127) / 255) as u8);
            d[3] = 255;
        }
    }
}

/// Three symmetric box-blur radii whose cascaded variance matches a Gaussian
/// of standard deviation `sigma` (Wells 1986 / W3C Filter Effects).
/// https://www.w3.org/TR/filter-effects-1/#feGaussianBlurElement
fn box_radii_for_sigma(sigma: f32) -> [usize; 3] {
    if sigma <= 0.5 {
        return [0, 0, 0];
    }
    let w_ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl.is_multiple_of(2) {
        wl = wl.saturating_sub(1);
    }
    wl = wl.max(1);
    let wu = wl + 2;
    let wl_f = wl as f32;
    let m_ideal =
        (12.0 * sigma * sigma - 3.0 * wl_f * wl_f - 12.0 * wl_f - 9.0) / (-4.0 * wl_f - 4.0);
    let m = m_ideal.round().clamp(0.0, 3.0) as usize;
    std::array::from_fn(|i| (if i < m { wl } else { wu }) / 2)
}

/// Approximates a 2D Gaussian blur of `sigma` on an opaque `w * h * 4` BGRA
/// buffer using 3 separable O(1)-per-pixel sliding-window box-blur passes
/// with clamped border replication.
fn blur_gaussian_opaque(pixels: &mut [u8], w: usize, h: usize, sigma: f32) {
    if w == 0 || h == 0 {
        return;
    }
    let radii = box_radii_for_sigma(sigma);
    if radii.iter().all(|&r| r == 0) {
        return;
    }
    let mut scratch = vec![0u8; w * h * 4];
    let mut col_sums = vec![[0u32; 3]; w];
    for r in radii {
        if r == 0 {
            continue;
        }
        blur_h_opaque(pixels, &mut scratch, w, h, r);
        blur_v_opaque(&scratch, pixels, w, h, r, &mut col_sums);
    }
}

fn blur_h_opaque(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    if w <= 1 || r == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let win = (2 * r + 1) as u32;
    let half = win / 2;
    let recip = (1u64 << 32).div_ceil(u64::from(win));
    let row_bytes = w * 4;
    for y in 0..h {
        let s_row = &src[y * row_bytes..(y + 1) * row_bytes];
        let d_row = &mut dst[y * row_bytes..(y + 1) * row_bytes];
        let first = [
            u32::from(s_row[0]),
            u32::from(s_row[1]),
            u32::from(s_row[2]),
        ];
        let mut sum = [
            first[0] * (r as u32 + 1),
            first[1] * (r as u32 + 1),
            first[2] * (r as u32 + 1),
        ];
        for k in 1..=r {
            let off = k.min(w - 1) * 4;
            sum[0] += u32::from(s_row[off]);
            sum[1] += u32::from(s_row[off + 1]);
            sum[2] += u32::from(s_row[off + 2]);
        }
        for x in 0..w {
            let d_off = x * 4;
            d_row[d_off] = ((u64::from(sum[0] + half) * recip) >> 32) as u8;
            d_row[d_off + 1] = ((u64::from(sum[1] + half) * recip) >> 32) as u8;
            d_row[d_off + 2] = ((u64::from(sum[2] + half) * recip) >> 32) as u8;
            d_row[d_off + 3] = 255;

            let leave = x.saturating_sub(r) * 4;
            let enter = (x + r + 1).min(w - 1) * 4;
            sum[0] = sum[0] + u32::from(s_row[enter]) - u32::from(s_row[leave]);
            sum[1] = sum[1] + u32::from(s_row[enter + 1]) - u32::from(s_row[leave + 1]);
            sum[2] = sum[2] + u32::from(s_row[enter + 2]) - u32::from(s_row[leave + 2]);
        }
    }
}

fn blur_v_opaque(
    src: &[u8],
    dst: &mut [u8],
    w: usize,
    h: usize,
    r: usize,
    col_sums: &mut [[u32; 3]],
) {
    if h <= 1 || r == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let win = (2 * r + 1) as u32;
    let half = win / 2;
    let recip = (1u64 << 32).div_ceil(u64::from(win));
    let row_bytes = w * 4;
    let first_row = &src[..row_bytes];
    let mult = r as u32 + 1;
    for (x, col) in col_sums.iter_mut().enumerate().take(w) {
        let off = x * 4;
        *col = [
            u32::from(first_row[off]) * mult,
            u32::from(first_row[off + 1]) * mult,
            u32::from(first_row[off + 2]) * mult,
        ];
    }
    for ky in 1..=r {
        let row = &src[ky.min(h - 1) * row_bytes..(ky.min(h - 1) + 1) * row_bytes];
        for (x, col) in col_sums.iter_mut().enumerate().take(w) {
            let off = x * 4;
            col[0] += u32::from(row[off]);
            col[1] += u32::from(row[off + 1]);
            col[2] += u32::from(row[off + 2]);
        }
    }
    for y in 0..h {
        let leave_y = y.saturating_sub(r);
        let enter_y = (y + r + 1).min(h - 1);
        let leave_row = &src[leave_y * row_bytes..(leave_y + 1) * row_bytes];
        let enter_row = &src[enter_y * row_bytes..(enter_y + 1) * row_bytes];
        let d_row = &mut dst[y * row_bytes..(y + 1) * row_bytes];
        for (x, col) in col_sums.iter_mut().enumerate().take(w) {
            let off = x * 4;
            d_row[off] = ((u64::from(col[0] + half) * recip) >> 32) as u8;
            d_row[off + 1] = ((u64::from(col[1] + half) * recip) >> 32) as u8;
            d_row[off + 2] = ((u64::from(col[2] + half) * recip) >> 32) as u8;
            d_row[off + 3] = 255;

            col[0] = col[0] + u32::from(enter_row[off]) - u32::from(leave_row[off]);
            col[1] = col[1] + u32::from(enter_row[off + 1]) - u32::from(leave_row[off + 1]);
            col[2] = col[2] + u32::from(enter_row[off + 2]) - u32::from(leave_row[off + 2]);
        }
    }
}

fn take_pwstr(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: COM allocated `ptr` with `CoTaskMemAlloc` via `IDesktopWallpaper`.
    unsafe {
        let s = ptr.to_string().unwrap_or_default();
        CoTaskMemFree(Some(ptr.0.cast()));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_wallpaper() -> WallpaperSource {
        WallpaperSource {
            position: WallpaperPosition::Fill,
            bg_color: Color::rgb(12, 34, 56),
            monitors: Vec::new(),
        }
    }

    #[test]
    fn a_monitor_without_a_picture_has_the_background_color() {
        let monitor = Rect::new(-1920, 0, 1920, 1080);
        let source = WallpaperSource {
            monitors: vec![(monitor, 96, String::new())],
            ..solid_wallpaper()
        };
        let cache = bake_all(source, 1).unwrap();
        assert_eq!(cache.color_at(monitor.center()), Some(cache.bg_color));
        assert_eq!(cache.color_at(Point::new(5, 5)), None, "another monitor");
        let space = Rect::new(-900, 200, 300, 200);
        assert_eq!(
            cache.color_under(monitor.center(), space),
            Some(cache.bg_color)
        );
    }

    #[test]
    fn nested_mica_paints_share_one_bake() {
        invalidate();
        let mut nested = None;
        let outer = snapshot_with(|| {
            nested = snapshot_with(|| Ok(solid_wallpaper()))?;
            Ok(solid_wallpaper())
        })
        .unwrap()
        .unwrap();
        assert!(Arc::ptr_eq(&outer, &nested.unwrap()));
        invalidate();
    }

    #[test]
    fn invalidation_during_a_shell_read_discards_the_stale_wallpaper() {
        invalidate();
        let stale = snapshot_with(|| {
            invalidate();
            Ok(solid_wallpaper())
        })
        .unwrap();
        assert!(stale.is_none());
        assert!(cached().is_none());
    }

    #[test]
    fn invalidate_clears_cache_and_advances_generation() {
        let before = GENERATION.load(Ordering::Acquire);
        invalidate();
        let after = GENERATION.load(Ordering::Acquire);
        assert_eq!(after, before.wrapping_add(1).max(1));
        assert!(cached().is_none());
    }

    #[test]
    fn separable_gaussian_blur_preserves_solid_color_and_diffuses_edges() {
        let mut solid = [210u8, 128, 42, 255].repeat(32 * 24);
        blur_gaussian_opaque(&mut solid, 32, 24, 15.0);
        for px in solid.as_chunks::<4>().0 {
            assert_eq!(px, &[210, 128, 42, 255]);
        }

        let (w, h) = (64usize, 32usize);
        let mut split = Vec::with_capacity(w * h * 4);
        for _ in 0..h {
            for x in 0..w {
                if x < w / 2 {
                    split.extend_from_slice(&[0, 0, 240, 255]);
                } else {
                    split.extend_from_slice(&[240, 0, 0, 255]);
                }
            }
        }
        blur_gaussian_opaque(&mut split, w, h, 8.0);
        let mid_off = ((h / 2) * w + w / 2) * 4;
        let mid = &split[mid_off..mid_off + 4];
        assert!(
            mid[0] > 90 && mid[2] > 90 && mid[3] == 255,
            "center mixes red and blue smoothly: {mid:?}"
        );
        let avg = average_color(&split).unwrap();
        assert!((i32::from(avg.r) - 120).abs() <= 2 && (i32::from(avg.b) - 120).abs() <= 2);
    }
}
