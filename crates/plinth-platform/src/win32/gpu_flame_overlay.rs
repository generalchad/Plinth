//! Burn's GPU flames overlay on Windows 11 (ROADMAP D12): a click-through
//! `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP` popup window
//! backed by `Windows.UI.Composition` and `d2d::gpu_flames`, sharing
//! `BurnField`, `flames::tongues`, `burn_smoke`, and `ash::flakes` with the
//! CPU `FlameOverlay` fallback.

use plinth_core::geometry::Rect;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_STYLE, GetWindowLongW, HTTRANSPARENT,
    IsWindowVisible, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WM_NCHITTEST,
    WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::render::ash::{self, Flake};
use crate::render::burn::{BurnField, FlameBase};
use crate::render::burn_smoke::{self, Canvas as SmokeCanvas, Scratch as SmokeScratch};
use crate::render::d2d::gpu_flames::GpuFlameRenderer;
use crate::render::flames::{self, Rows, SPACING, Tongue};
use crate::render::gpu_flames::{self, SparkStreak};
use crate::win32::composition::OverlayVisuals;
use crate::win32::layered_overlay::{is_topmost, position_above_owner};
use crate::win32::window_class::{self, WindowClass};

const CLASS_NAME: PCWSTR = w!("PlinthGpuOverlay");

pub(crate) struct GpuFlameOverlay {
    // Visuals and renderer drop before `hwnd` is destroyed in `Drop`.
    renderer: Option<GpuFlameRenderer>,
    visuals: Option<OverlayVisuals>,
    hwnd: HWND,
    owner: HWND,
    rect: Rect,
    field: BurnField,
    bases: Vec<FlameBase>,
    tongues: Vec<Tongue>,
    sparks: Vec<SparkStreak>,
    flakes: Vec<Flake>,
    smoke_pixels: Vec<u32>,
    smoke: SmokeScratch,
    smoke_rows: Rows,
    space_height: f32,
    dpi: u32,
    seed: u32,
}

impl GpuFlameOverlay {
    /// Creates a GPU-accelerated flame overlay for composed space window
    /// `owner` at `rect` (screen coordinates) on a display of `dpi`. Returns
    /// `None` for hosted child windows, empty rects, or if composition/D2D
    /// setup fails (allowing callers to fall back to CPU `FlameOverlay`).
    pub(crate) fn create(owner: HWND, rect: Rect, dpi: u32, detail: u8, seed: u32) -> Option<Self> {
        // SAFETY: plain style query on a live space window.
        let style = unsafe { GetWindowLongW(owner, GWL_STYLE) } as u32;
        if style & WS_CHILD.0 != 0 || rect.is_empty() {
            return None;
        }
        let expanded = overlay_rect(rect, dpi);
        let (width, height) = (expanded.width.max(1) as u32, expanded.height.max(1) as u32);

        // SAFETY: window and composition creation on the UI thread; on error
        // every created resource is cleaned up before returning `None`.
        let (hwnd, visuals, renderer) = unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            window_class::register(WindowClass::new(CLASS_NAME, Some(wndproc))).ok()?;
            let mut ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;
            if is_topmost(owner) {
                ex_style |= WS_EX_TOPMOST;
            }
            let hwnd = CreateWindowExW(
                ex_style,
                CLASS_NAME,
                PCWSTR::null(),
                WS_POPUP,
                expanded.x,
                expanded.y,
                expanded.width,
                expanded.height,
                Some(owner),
                None,
                Some(instance),
                None,
            )
            .ok()?;
            crate::win32::dwm::exclude_from_peek(hwnd);
            crate::win32::screen_capture::follow(hwnd, owner);
            position_above_owner(hwnd, owner, false);

            let Ok(visuals) = OverlayVisuals::create(hwnd, (width, height)) else {
                let _ = DestroyWindow(hwnd);
                return None;
            };
            let Ok(device) = visuals.device() else {
                drop(visuals);
                let _ = DestroyWindow(hwnd);
                return None;
            };
            let Ok(renderer) = GpuFlameRenderer::new(&device, (width, height), dpi, seed) else {
                drop(visuals);
                let _ = DestroyWindow(hwnd);
                return None;
            };
            (hwnd, visuals, renderer)
        };

        Some(Self {
            renderer: Some(renderer),
            visuals: Some(visuals),
            hwnd,
            owner,
            rect: expanded,
            field: BurnField::for_space((rect.width as f32, rect.height as f32), detail, seed, dpi),
            bases: Vec::new(),
            tongues: Vec::new(),
            sparks: Vec::new(),
            flakes: Vec::new(),
            smoke_pixels: vec![0u32; (width * height) as usize],
            smoke: SmokeScratch::default(),
            smoke_rows: Rows::ALL,
            space_height: rect.height as f32,
            dpi,
            seed,
        })
    }

    /// Follows `owner` to `rect`; returns `false` if its size changed so the
    /// caller rebuilds the overlay and its `BurnField`.
    pub(crate) fn follow(&mut self, rect: Rect) -> bool {
        let next = overlay_rect(rect, self.dpi);
        if next.width != self.rect.width || next.height != self.rect.height {
            return false;
        }
        if next.x != self.rect.x || next.y != self.rect.y {
            self.rect = next;
            // SAFETY: moving our own click-through popup window.
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    next.x,
                    next.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        true
    }

    /// Draws one frame of Burn's smoke, flames (+ sparks + bloom), and ash at
    /// `gone` and clock `time` (seconds).
    pub(crate) fn draw(&mut self, gone: f32, time: f32) {
        let front = self.field.front(gone);
        self.field.flame_bases(front, SPACING, &mut self.bases);
        flames::tongues(
            &self.bases,
            self.space_height,
            self.dpi,
            time,
            self.seed,
            &mut self.tongues,
        );
        gpu_flames::spark_streaks(&self.tongues, time, &mut self.sparks);
        let scale = self.dpi.max(1) as f32 / 96.0;
        ash::flakes(&self.field, front, time, scale, &mut self.flakes);

        let (width, height) = (self.rect.width as u32, self.rect.height as u32);
        let prev_smoke = self.smoke_rows;
        let mut next_smoke = prev_smoke;
        burn_smoke::paint(
            SmokeCanvas {
                pixels: &mut self.smoke_pixels,
                width,
                height,
            },
            &self.field,
            front,
            time,
            &mut self.smoke,
            &mut next_smoke,
        );
        self.smoke_rows = next_smoke;

        let (Some(renderer), Some(visuals)) = (&self.renderer, &mut self.visuals) else {
            return;
        };
        let dirty_smoke = prev_smoke.union(next_smoke);
        if let Err(error) = renderer.upload_smoke(&self.smoke_pixels, dirty_smoke) {
            tracing::debug!(%error, "gpu flame smoke upload failed");
            return;
        }
        if let Err(error) = renderer.prepare_flames(&self.tongues, &self.sparks, time) {
            tracing::debug!(%error, "gpu flame render failed");
            return;
        }
        let Ok((surface_ctx, origin)) = visuals.begin_draw() else {
            return;
        };
        // SAFETY: `surface_ctx` is active from `begin_draw` on the shared device.
        unsafe {
            renderer.composite(
                &surface_ctx,
                origin,
                !next_smoke.is_empty(),
                !self.tongues.is_empty(),
                &self.flakes,
            );
        }
        if let Err(error) = visuals.end_draw() {
            tracing::debug!(%error, "gpu flame surface end_draw failed");
            return;
        }
        // SAFETY: visibility query on our own window.
        unsafe {
            if !IsWindowVisible(self.hwnd).as_bool() {
                position_above_owner(self.hwnd, self.owner, true);
            }
        }
    }
}

impl Drop for GpuFlameOverlay {
    fn drop(&mut self) {
        // Release D2D/composition objects before destroying their target HWND.
        self.renderer = None;
        self.visuals = None;
        // SAFETY: destroying the popup window created in `create`.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn overlay_rect(rect: Rect, dpi: u32) -> Rect {
    let (side, top) = flames::margins(dpi);
    let (width, height) = flames::overlay_size(rect.width as u32, rect.height as u32, dpi);
    Rect::new(
        rect.x - side as i32,
        rect.y - top as i32,
        width as i32,
        height as i32,
    )
}

unsafe extern "system" fn wndproc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    // SAFETY: forwarding Windows' own arguments unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOMOVE, ShowWindow, WindowFromPoint,
    };

    #[test]
    fn gpu_overlay_rect_matches_cpu_flame_margins() {
        let rect = Rect::new(300, 200, 240, 160);
        let (side, top) = flames::margins(144);
        let expanded = overlay_rect(rect, 144);
        assert_eq!(
            (expanded.x, expanded.y),
            (300 - side as i32, 200 - top as i32)
        );
        assert_eq!(
            (expanded.width, expanded.height),
            (240 + 2 * side as i32, 160 + top as i32)
        );
    }

    #[test]
    fn gpu_flame_overlay_draws_and_passes_clicks_through() {
        unsafe extern "system" fn backing_proc(w: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            // SAFETY: forwarding Windows' own message arguments.
            unsafe { DefWindowProcW(w, m, wp, lp) }
        }
        // SAFETY: self-contained Win32 windows and composition on test thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if !crate::win32::composition::start(false, false) {
                return;
            }
            let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
            window_class::register(WindowClass::new(
                w!("PlinthGpuFlameTestBacking"),
                Some(backing_proc),
            ))
            .unwrap();
            let rect = Rect::new(140, 240, 200, 140);
            let owner = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("PlinthGpuFlameTestBacking"),
                w!("gpu flame test owner"),
                WS_POPUP,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                None,
                None,
                Some(instance),
                None,
            )
            .expect("owner window");
            let _ = ShowWindow(owner, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                owner,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );

            let mut overlay =
                GpuFlameOverlay::create(owner, rect, 96, 5, 7).expect("gpu flame overlay");
            overlay.draw(0.5, 0.25);
            assert!(IsWindowVisible(overlay.hwnd).as_bool());
            let center = POINT {
                x: rect.x + rect.width / 2,
                y: rect.y + rect.height / 2,
            };
            assert_ne!(
                WindowFromPoint(center),
                overlay.hwnd,
                "GPU composition overlay must pass clicks through"
            );
            assert!(overlay.follow(rect.offset(10, 10)));
            assert!(!overlay.follow(Rect::new(rect.x, rect.y, rect.width + 20, rect.height)));
            drop(overlay);
            let _ = DestroyWindow(owner);
            crate::win32::composition::release();
            crate::render::d2d::release_graphics();
        }
    }
}
