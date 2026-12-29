//! A layered popup window that floats beside or above a space window for an
//! animation effect: per-pixel alpha, click-through, never activated, and
//! owned by the space window so it stays above it and closes with it. It is
//! placed directly above the space in the space's z-order band when made and
//! again whenever it shows (`position_above_owner`).

use std::time::Instant;

use plinth_core::geometry::Rect;
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetWindow,
    GetWindowLongW, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, IsWindowVisible, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos, ULW_ALPHA,
    UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect, WINDOW_EX_STYLE, WS_CHILD, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::render::flames::Rows;
use crate::win32::window_class::{self, WindowClass};

const CLASS_NAME: PCWSTR = w!("PlinthOverlay");

/// An owned layered window and its top-down 32-bpp DIB section.
pub(crate) struct LayeredOverlay {
    hwnd: HWND,
    /// The space window the overlay floats above.
    owner: HWND,
    origin: POINT,
    size: SIZE,
    moved: bool,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    /// The DIB section's pixels, `size.cx * size.cy` premultiplied BGRA,
    /// owned by `bitmap`.
    bits: *mut u32,
}

impl LayeredOverlay {
    /// Creates an overlay owned by `owner` at `rect` (screen coordinates).
    /// Returns `None` for a desktop-hosted space, a child window with nothing
    /// to float above, an empty rect, or when Windows refuses the window or its
    /// bitmap.
    pub(crate) fn create(owner: HWND, rect: Rect) -> Option<Self> {
        // SAFETY: a style query on the live space window.
        let style = unsafe { GetWindowLongW(owner, GWL_STYLE) } as u32;
        if style & WS_CHILD.0 != 0 || rect.is_empty() {
            return None;
        }
        let origin = POINT {
            x: rect.x,
            y: rect.y,
        };
        let size = SIZE {
            cx: rect.width,
            cy: rect.height,
        };
        // SAFETY: plain window and GDI object creation; every object made
        // here is released in `Drop`, or right here if a later step fails.
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            window_class::register(WindowClass::new(CLASS_NAME, Some(wndproc))).ok()?;
            let mut ex_style =
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if is_topmost(owner) {
                ex_style |= WS_EX_TOPMOST;
            }
            let hwnd = CreateWindowExW(
                ex_style,
                CLASS_NAME,
                PCWSTR::null(),
                WS_POPUP,
                origin.x,
                origin.y,
                size.cx,
                size.cy,
                Some(owner),
                None,
                Some(instance),
                None,
            )
            .ok()?;
            crate::win32::dwm::exclude_from_peek(hwnd);
            crate::win32::screen_capture::follow(hwnd, owner);
            position_above_owner(hwnd, owner, false);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    // Negative: top-down rows, matching pixel buffers.
                    biHeight: -size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DestroyWindow(hwnd);
                return None;
            };
            let memory = CreateCompatibleDC(None);
            let previous = SelectObject(memory, bitmap.into());
            Some(Self {
                hwnd,
                owner,
                origin,
                size,
                moved: true,
                memory,
                bitmap,
                previous,
                bits: bits.cast(),
            })
        }
    }

    /// Follows the space to `rect`; the overlay moves at its next `present`.
    /// Returns false for a rect of another size, which needs a new overlay.
    pub(crate) fn follow(&mut self, rect: Rect) -> bool {
        let size = SIZE {
            cx: rect.width,
            cy: rect.height,
        };
        if size != self.size {
            return false;
        }
        let origin = POINT {
            x: rect.x,
            y: rect.y,
        };
        if origin != self.origin {
            self.origin = origin;
            self.moved = true;
        }
        true
    }

    pub(crate) fn pixel_size(&self) -> (u32, u32) {
        (self.size.cx as u32, self.size.cy as u32)
    }

    pub(crate) fn pixels(&mut self) -> &mut [u32] {
        let (width, height) = self.pixel_size();
        // SAFETY: `bits` points at the DIB section's `width * height`
        // pixels, which `bitmap` owns and keeps alive while `self` lives;
        // nothing else touches them.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (width * height) as usize) }
    }

    /// Uploads `dirty` rows of the pixel buffer (or the whole buffer on the
    /// first frame or after `follow` moves the window) and shows the overlay
    /// directly above its owner if hidden. Only a visible upload can
    /// take over from the live space.
    pub(crate) fn present(&mut self, dirty: Rows) -> bool {
        let Some(dirty_area) = dirty_rect(self.size, self.moved, dirty) else {
            return false;
        };
        self.present_area(dirty_area)
    }

    /// Uploads only the tight 2D `dirty` rect (or the whole buffer after
    /// `follow` moves the window) and shows the overlay if hidden.
    pub(crate) fn present_rect(&mut self, dirty: Option<Rect>) -> bool {
        let Some(dirty_area) = dirty_box(self.size, self.moved, dirty) else {
            return false;
        };
        self.present_area(dirty_area)
    }

    fn present_area(&mut self, dirty_area: Option<RECT>) -> bool {
        // Per-pixel alpha from premultiplied source pixels.
        // https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-updatelayeredwindowindirect
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let source_origin = POINT::default();
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: HDC::default(),
            pptDst: &self.origin,
            psize: &self.size,
            hdcSrc: self.memory,
            pptSrc: &source_origin,
            crKey: COLORREF(0),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty_area
                .as_ref()
                .map_or(std::ptr::null(), std::ptr::from_ref),
        };
        let started = Instant::now();
        // SAFETY: our own layered window and memory DC; `info`'s pointers stay
        // valid for the duration of the synchronous call, and
        // UpdateLayeredWindowIndirect copies only `prcDirty` (or the full
        // buffer when null).
        let result = unsafe { UpdateLayeredWindowIndirect(self.hwnd, &info) };
        tracing::trace!(
            elapsed_us = started.elapsed().as_micros() as u64,
            full = dirty_area.is_none(),
            "layered overlay present"
        );
        if let Err(error) = result.ok() {
            tracing::debug!(%error, "overlay could not be drawn");
            return false;
        }
        self.moved = false;
        // SAFETY: visibility queries on our own window on its owning thread.
        unsafe {
            if !IsWindowVisible(self.hwnd).as_bool() {
                self.show();
                return IsWindowVisible(self.hwnd).as_bool();
            }
        }
        true
    }

    /// Shows the overlay directly above its space, under every app above it.
    ///
    /// Owning keeps the overlay above the space, but no lower: shown as
    /// made, it sat at the top of the z-order, so the flames burned over
    /// every app in front of the space (seen 2026-10-19).
    fn show(&self) {
        position_above_owner(self.hwnd, self.owner, true);
    }
}

/// The dirty rectangle to upload for `dirty`: `None` skips the upload,
/// `Some(None)` sends the whole buffer (`prcDirty = null`), and `Some(Some)`
/// limits the upload to `dirty`'s rows clamped to the window.
fn dirty_rect(size: SIZE, moved: bool, dirty: Rows) -> Option<Option<RECT>> {
    if moved || dirty == Rows::ALL {
        return Some(None);
    }
    if dirty.is_empty() {
        return None;
    }
    let height = size.cy.max(0) as u32;
    let top = dirty.top().min(height);
    let bottom = dirty.bottom().min(height);
    if top >= bottom {
        return None;
    }
    Some(Some(RECT {
        left: 0,
        top: top as i32,
        right: size.cx,
        bottom: bottom as i32,
    }))
}

/// The tight 2D dirty rectangle to upload for `dirty`: `None` skips the upload,
/// `Some(None)` sends the whole buffer after a move, and `Some(Some)` clamps
/// `dirty` to the window bounds.
fn dirty_box(size: SIZE, moved: bool, dirty: Option<Rect>) -> Option<Option<RECT>> {
    if moved {
        return Some(None);
    }
    let rect = dirty?;
    if size.cx <= 0 || size.cy <= 0 || rect.is_empty() {
        return None;
    }
    let left = rect.x.clamp(0, size.cx);
    let top = rect.y.clamp(0, size.cy);
    let right = rect.right().clamp(0, size.cx);
    let bottom = rect.bottom().clamp(0, size.cy);
    if left >= right || top >= bottom {
        return None;
    }
    Some(Some(RECT {
        left,
        top,
        right,
        bottom,
    }))
}

/// The `hwndInsertAfter` that puts `overlay` directly above its owner in the
/// owner's z-order band, or `None` when it is there already. `above_owner` is
/// the window directly above the owner in that same band, if any.
fn slot_above_owner(overlay: HWND, above_owner: Option<HWND>, owner_topmost: bool) -> Option<HWND> {
    match (above_owner, owner_topmost) {
        (Some(above), _) if above == overlay => None,
        (Some(above), _) => Some(above),
        (None, true) => Some(HWND_TOPMOST),
        (None, false) => Some(HWND_TOP),
    }
}

impl Drop for LayeredOverlay {
    fn drop(&mut self) {
        // SAFETY: the objects were made by `create` on this thread and are
        // released once. The window may already be gone with its owner, in
        // which case DestroyWindow fails harmlessly.
        unsafe {
            SelectObject(self.memory, self.previous);
            let _ = DeleteDC(self.memory);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Places `window` directly above `owner`, in the owner's z-order band, and
/// shows it when `show` is true.
///
/// Ownership keeps an overlay above its owner but does not put it there:
/// Windows creates a new owned popup at the top of its band, so Burn's flames
/// drew over every application (seen 2026-10-22). A topmost owner (`--on-top`,
/// Peek, Win+D shield) needs a topmost overlay, or it would land below the
/// space it belongs to.
fn position_above_owner(window: HWND, owner: HWND, show: bool) {
    // SAFETY: both are live windows, `owner` from `create` and `window` made
    // on this thread with `DefWindowProcW`, so SetWindowPos does not re-enter
    // the app.
    unsafe {
        let owner_topmost = is_topmost(owner);
        if is_topmost(window) != owner_topmost {
            let band = if owner_topmost {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let _ = SetWindowPos(
                window,
                Some(band),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        // `SetWindowPos` inserts `window` below `hWndInsertAfter`, so the slot
        // above the owner is the window above it now in the same band.
        let above = GetWindow(owner, GW_HWNDPREV)
            .ok()
            .filter(|above| is_topmost(*above) == owner_topmost);
        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if show {
            flags |= SWP_SHOWWINDOW;
        }
        let (after, flags) = match slot_above_owner(window, above, owner_topmost) {
            Some(after) => (Some(after), flags),
            None => (None, flags | SWP_NOZORDER),
        };
        if let Err(error) = SetWindowPos(window, after, 0, 0, 0, 0, flags) {
            tracing::debug!(%error, "the overlay could not be placed above its space");
        }
    }
}

/// Whether `window` sits in the topmost band.
///
/// # Safety
/// `window` is a live window.
fn is_topmost(window: HWND) -> bool {
    // SAFETY: a plain style query on a live window.
    let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
    WINDOW_EX_STYLE(style).contains(WS_EX_TOPMOST)
}

unsafe extern "system" fn wndproc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: forwarding Windows' own arguments unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_BOTTOM, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WS_POPUP,
    };
    use windows::core::w;

    use super::*;

    fn window(id: usize) -> HWND {
        HWND(id as *mut core::ffi::c_void)
    }

    #[test]
    fn the_flames_go_directly_above_their_space() {
        let (overlay, app) = (window(1), window(2));
        assert_eq!(slot_above_owner(overlay, Some(app), false), Some(app));
        assert_eq!(slot_above_owner(overlay, Some(overlay), false), None);
        assert_eq!(slot_above_owner(overlay, None, false), Some(HWND_TOP));
        assert_eq!(slot_above_owner(overlay, Some(app), true), Some(app));
        assert_eq!(slot_above_owner(overlay, Some(overlay), true), None);
        assert_eq!(slot_above_owner(overlay, None, true), Some(HWND_TOPMOST));
    }

    #[test]
    fn the_overlay_starts_directly_above_a_topmost_owner_below_another_topmost() {
        // SAFETY: windows made on this thread and destroyed before it ends.
        unsafe {
            let owner = CreateWindowExW(
                WS_EX_TOPMOST,
                w!("Static"),
                w!("topmost overlay test owner"),
                WS_POPUP,
                -30000,
                -30000,
                100,
                100,
                None,
                None,
                None,
                None,
            )
            .expect("a topmost owner window");
            let top = CreateWindowExW(
                WS_EX_TOPMOST,
                w!("Static"),
                w!("topmost overlay test ceiling"),
                WS_POPUP,
                -30000,
                -30000,
                100,
                100,
                None,
                None,
                None,
                None,
            )
            .expect("a topmost ceiling window");
            let _ = SetWindowPos(
                top,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let _ = SetWindowPos(
                owner,
                Some(top),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            // SAFETY: read-only z-order walk over live windows on this thread.
            let is_above = |higher: HWND, lower: HWND| {
                let mut cur = GetWindow(lower, GW_HWNDPREV).ok();
                while let Some(hwnd) = cur {
                    if hwnd == higher {
                        return true;
                    }
                    cur = GetWindow(hwnd, GW_HWNDPREV).ok();
                }
                false
            };
            assert!(is_above(top, owner), "owner starts below top");
            let overlay = LayeredOverlay::create(owner, Rect::new(-30000, -30000, 80, 60))
                .expect("a topmost overlay window");
            assert!(
                is_topmost(overlay.hwnd),
                "overlay matches its owner's topmost band"
            );
            assert_eq!(
                GetWindow(owner, GW_HWNDPREV).ok(),
                Some(overlay.hwnd),
                "overlay sits directly above its topmost owner"
            );
            assert!(
                is_above(top, overlay.hwnd),
                "overlay stays below higher topmost windows"
            );
            overlay.show();
            assert!(is_topmost(overlay.hwnd), "overlay stays topmost after show");
            assert_eq!(
                GetWindow(owner, GW_HWNDPREV).ok(),
                Some(overlay.hwnd),
                "overlay stays directly above its topmost owner after show"
            );
            assert!(
                is_above(top, overlay.hwnd),
                "overlay stays below higher topmost windows after show"
            );
            drop(overlay);
            let _ = DestroyWindow(top);
            let _ = DestroyWindow(owner);
        }
    }

    #[test]
    fn the_overlay_starts_above_its_owner_and_stays_visible_after_handoff() {
        // SAFETY: windows made on this thread and destroyed before it ends.
        unsafe {
            let owner = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("overlay test owner"),
                WS_POPUP,
                -30000,
                -30000,
                100,
                100,
                None,
                None,
                None,
                None,
            )
            .expect("an owner window");
            let _ = ShowWindow(owner, SW_SHOWNOACTIVATE);
            // A space is pinned at the bottom, where Windows' placement for a
            // new owned popup is most obviously wrong.
            let _ = SetWindowPos(
                owner,
                Some(HWND_BOTTOM),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let mut overlay = LayeredOverlay::create(owner, Rect::new(-30000, -30000, 80, 60))
                .expect("an overlay window");
            assert_eq!(
                GetWindow(owner, GW_HWNDPREV).ok(),
                Some(overlay.hwnd),
                "the overlay sits directly above the space it belongs to"
            );
            overlay.pixels().fill(0xff00_0000);
            assert!(overlay.present(Rows::ALL));
            assert!(IsWindowVisible(owner).as_bool());
            assert!(IsWindowVisible(overlay.hwnd).as_bool());
            let _ = ShowWindow(owner, SW_HIDE);
            assert!(IsWindowVisible(overlay.hwnd).as_bool());
            drop(overlay);
            let _ = DestroyWindow(owner);
        }
    }

    #[test]
    fn dirty_rect_skips_empty_sends_whole_on_move_and_clamps_rows() {
        let size = SIZE { cx: 200, cy: 120 };
        let band = |from, to| {
            let mut pixels = vec![0u32; 200 * 120];
            let mut rows = Rows::ALL;
            let tongue = crate::render::flames::Tongue {
                x: 100.0,
                y: to as f32,
                height: (to - from) as f32,
                width: 10.0,
                heat: 1.0,
                phase: 0.0,
                scale: 1.0,
                seed: 1,
                col: 0,
            };
            crate::render::flames::paint(&mut pixels, 200, 120, &[tongue], 0.0, &mut rows);
            rows
        };
        let mut cleared = Rows::ALL;
        let mut buf = vec![0u32; 200 * 120];
        crate::render::flames::paint(&mut buf, 200, 120, &[], 0.0, &mut cleared);

        assert_eq!(dirty_rect(size, false, cleared), None);
        assert_eq!(dirty_rect(size, true, cleared), Some(None));
        assert_eq!(dirty_rect(size, false, Rows::ALL), Some(None));

        let rows = band(30, 80);
        let rect = dirty_rect(size, false, rows).unwrap().unwrap();
        assert_eq!(rect.left, 0);
        assert_eq!(rect.right, 200);
        assert_eq!(rect.top, rows.top() as i32);
        assert_eq!(rect.bottom, rows.bottom().min(120) as i32);
        assert_eq!(dirty_rect(SIZE { cx: 200, cy: 0 }, false, rows), None);
    }

    #[test]
    fn dirty_box_skips_empty_sends_whole_on_move_and_clamps_bounds() {
        let size = SIZE { cx: 200, cy: 120 };
        assert_eq!(dirty_box(size, false, None), None);
        assert_eq!(dirty_box(size, true, None), Some(None));
        assert_eq!(
            dirty_box(size, false, Some(Rect::new(210, 10, 50, 50))),
            None
        );
        assert_eq!(
            dirty_box(size, false, Some(Rect::new(-10, 20, 40, 150))),
            Some(Some(RECT {
                left: 0,
                top: 20,
                right: 30,
                bottom: 120,
            }))
        );
    }

    #[test]
    fn follow_tracks_origin_changes_and_rejects_resizes() {
        // SAFETY: windows made on this thread and destroyed before it ends.
        unsafe {
            let owner = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("overlay follow test owner"),
                WS_POPUP,
                -30000,
                -30000,
                100,
                100,
                None,
                None,
                None,
                None,
            )
            .expect("an owner window");
            let mut overlay = LayeredOverlay::create(owner, Rect::new(-30000, -30000, 80, 60))
                .expect("an overlay window");
            assert!(
                overlay.moved,
                "new overlay starts moved so first frame shows all"
            );
            overlay.moved = false;
            assert!(overlay.follow(Rect::new(-30000, -30000, 80, 60)));
            assert!(!overlay.moved, "unchanged rect leaves moved clear");
            assert!(overlay.follow(Rect::new(-29950, -30000, 80, 60)));
            assert!(overlay.moved, "moving marks the overlay moved");
            assert!(!overlay.follow(Rect::new(-29950, -30000, 90, 60)));
            drop(overlay);
            let _ = DestroyWindow(owner);
        }
    }
}
