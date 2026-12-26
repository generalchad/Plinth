//! The pictures in the review window, and those it asks its caller to draw.

use plinth_core::geometry::{Rect, Size};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HGDIOBJ, InvalidateRect};
use windows::Win32::UI::Controls::I_IMAGENONE;

use crate::render::d2d::{PreparedScene, render_snapshot, render_space_preview};
use crate::render::{Icon, SpaceScene};
use crate::win32::drag_image::dib;
use crate::win32::icons::resample_fit;
use crate::win32::space_window::resting_frame;

use super::{ROW_HEIGHT, ROW_ICON, rows, with_state};

/// The room around the picture of the space, at 96 DPI.
const SPACE_MARGIN: i32 = 16;

/// What the review window asks its caller to draw, since only the caller
/// knows the apps and how a space looks.
pub trait ReviewPictures {
    /// The icon of an app, by its place in the list the review was made from.
    fn icon(&mut self, app: usize) -> Option<Icon>;

    /// The space the review would open. Asked for only by a review with
    /// choices to look through.
    fn space(&mut self, _: &OpenedSpace) -> Option<SpacePicture> {
        None
    }
}

/// The space a review would open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedSpace {
    pub title: String,
    pub rect: Rect,
    /// What it would hold, by place in the list the review was made from.
    pub apps: Vec<usize>,
}

/// A space to draw as its window would.
#[derive(Debug, Clone, PartialEq)]
pub struct SpacePicture {
    pub scene: SpaceScene,
    pub size: Size,
    /// The DPI of the monitor it opens on.
    pub dpi: u32,
}

/// An owner-drawn control and the finished picture it shows.
#[derive(Default)]
pub(super) struct Canvas {
    pub(super) control: Option<HWND>,
    pub(super) size: (i32, i32),
    pub(super) bitmap: Option<HBITMAP>,
}

impl Canvas {
    pub(super) fn new(control: Option<HWND>, size: (i32, i32)) -> Self {
        Self {
            control,
            size,
            bitmap: None,
        }
    }

    /// Takes a new picture and frees the last one. Returns the control to
    /// repaint.
    pub(super) fn show(&mut self, picture: Option<&Icon>) -> Option<HWND> {
        self.free();
        self.bitmap = picture.and_then(|picture| dib(picture, true));
        self.control
    }

    fn free(&mut self) {
        if let Some(bitmap) = self.bitmap.take() {
            // SAFETY: the bitmap is ours, and `draw_picture` selects it out
            // of its DC before it returns.
            let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
        }
    }

    /// Its size as a picture's, never empty.
    pub(super) fn pixels(&self) -> (u32, u32) {
        (self.size.0.max(1) as u32, self.size.1.max(1) as u32)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        self.free();
    }
}

/// Which of the caller's pictures no longer show the review as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stale {
    pub(super) icons: bool,
    pub(super) space: bool,
}

/// Brings the caller's pictures in line with the review. The modal loop runs
/// it between messages, so what the caller does to draw them never happens
/// inside the window procedure.
pub(super) unsafe fn dress(window: HWND, pictures: &mut dyn ReviewPictures) {
    // SAFETY: as `dress_rows` and `dress_space` require.
    unsafe {
        dress_rows(window, pictures);
        dress_space(window, pictures);
    }
}

/// Gives the rows their icons, each app's drawn once.
unsafe fn dress_rows(window: HWND, pictures: &mut dyn ReviewPictures) {
    // SAFETY: `pictures` and the list are only used outside the borrows.
    unsafe {
        let Some((list, apps, missing)) = with_state(window, |state| {
            if !std::mem::take(&mut state.stale.icons) {
                return None;
            }
            let rows = state.review.borrow().rows();
            let apps: Vec<Option<usize>> = rows.iter().map(|row| row.app).collect();
            let missing = apps.iter().flatten().copied();
            let missing: Vec<usize> = missing
                .filter(|app| !state.app_images.contains_key(app))
                .collect();
            Some((state.list?, apps, missing))
        })
        .flatten() else {
            return;
        };
        let icon = |app| (app, pictures.icon(app));
        let icons: Vec<(usize, Option<Icon>)> = missing.into_iter().map(icon).collect();
        let Some(images) = with_state(window, |state| {
            let size = (state.chrome.s(ROW_ICON), state.chrome.s(ROW_HEIGHT));
            for (app, icon) in icons {
                let image = rows::add_icon(state.images, icon.as_ref(), size);
                state.app_images.insert(app, image);
            }
            let image = |app: &Option<usize>| {
                let image = app.and_then(|app| state.app_images.get(&app));
                image.copied().unwrap_or(I_IMAGENONE)
            };
            apps.iter().map(image).collect::<Vec<i32>>()
        }) else {
            return;
        };
        rows::set_icons(list, &images);
    }
}

/// Draws the space the review would open.
unsafe fn dress_space(window: HWND, pictures: &mut dyn ReviewPictures) {
    // SAFETY: `pictures` is only used outside the borrows.
    unsafe {
        let Some((opened, size, look)) = with_state(window, |state| {
            state.space.control?;
            if !std::mem::take(&mut state.stale.space) {
                return None;
            }
            let review = state.review.borrow();
            let place = review.titles().pop().zip(review.new_rects().pop());
            let opened = place.map(|(title, rect)| {
                let rows = review.rows().into_iter().filter(|row| row.checked);
                OpenedSpace {
                    title,
                    rect,
                    apps: rows.filter_map(|row| row.app).collect(),
                }
            });
            Some((opened, state.space.pixels(), state.look()))
        })
        .flatten() else {
            return;
        };
        let picture = opened.and_then(|opened| pictures.space(&opened));
        let margin = SPACE_MARGIN * look.dpi as i32 / 48;
        let room = Size::new(size.0 as i32 - margin, size.1 as i32 - margin);
        let space = picture.and_then(|picture| paint_space(picture, room));
        let drawn = render_space_preview(size, space.as_ref(), look);
        let control = with_state(window, |state| state.space.show(drawn.as_ref()));
        if let Some(control) = control.flatten() {
            let _ = InvalidateRect(Some(control), None, false);
        }
    }
}

/// `picture` as its window would draw it, scaled down where `room` is
/// smaller.
fn paint_space(picture: SpacePicture, room: Size) -> Option<Icon> {
    let size = picture.size;
    let frame = resting_frame(picture.scene.style, picture.dpi);
    let prepared = PreparedScene::new(picture.scene);
    let painted = render_snapshot(&prepared, frame, size.width, size.height)?.into_icon();
    let share = |room: i32, side: i32| f64::from(room.max(1)) / f64::from(side);
    let scale = share(room.width, size.width).min(share(room.height, size.height));
    if scale >= 1.0 {
        return Some(painted);
    }
    let longest = f64::from(size.width.max(size.height)) * scale;
    Some(resample_fit(&painted, (longest as u32).max(1)))
}
