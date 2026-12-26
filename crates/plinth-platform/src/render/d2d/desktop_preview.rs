//! Draws the pictures in a review window: the small one of the desktop
//! (ROADMAP D54), and the one of the space it would open (D58).

use plinth_core::review::{DesktopScene, PreviewShape};

use super::*;
use crate::render::BASE_DPI;

/// The picture's margin, and how far a monitor's own margin sits inside it,
/// at 96 DPI.
const MARGIN: i32 = 10;
/// The corners of a monitor and of a space, at 96 DPI.
const MONITOR_RADIUS: f32 = 6.0;
const SPACE_RADIUS: f32 = 4.0;
/// A drawn title bar's height, at 96 DPI, and the narrowest space that still
/// gets its title.
const TITLE_HEIGHT: f32 = 18.0;
const TITLE_MIN_WIDTH: f32 = 34.0;
/// An icon's drawn side as a share of its cell's width.
const ICON_SHARE: f32 = 0.5;

/// What the picture is drawn on and in.
#[derive(Clone, Copy)]
pub(crate) struct PreviewLook {
    pub dpi: u32,
    pub dark: bool,
    pub background: Color,
    pub accent: Color,
}

impl PreviewLook {
    fn scale(self) -> f32 {
        self.dpi as f32 / BASE_DPI as f32
    }

    /// What stands for the wallpaper.
    fn wallpaper(self) -> Color {
        if self.dark {
            Color::rgb(0x1D, 0x3A, 0x5C)
        } else {
            Color::rgb(0x9C, 0xC3, 0xE8)
        }
    }
}

/// An opaque picture of `width` × `height` pixels on the look's background,
/// with what `draw` draws on it. Needs COM on this thread (for WIC).
///
/// `draw` runs between `BeginDraw` and `EndDraw`.
fn on_background(
    (width, height): (u32, u32),
    look: PreviewLook,
    draw: impl FnOnce(&Graphics, &ID2D1RenderTarget, &ID2D1SolidColorBrush),
) -> Option<Icon> {
    let graphics = graphics().ok()?;
    let empty = vec![0u8; (width * height * 4) as usize];
    // SAFETY: the WIC bitmap is sized `width * height * 4` matching `empty`;
    // drawing runs between `BeginDraw` and `EndDraw`, and `to_icon` copies the
    // pixels out before the target and bitmap drop.
    unsafe {
        let pixels = graphics
            .wic
            .CreateBitmapFromMemory(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                width * 4,
                &empty,
            )
            .ok()?;
        let target = graphics
            .d2d
            .CreateWicBitmapRenderTarget(&pixels, &render_target_properties())
            .ok()?;
        target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target
            .CreateSolidColorBrush(&color_f(Color::TRANSPARENT), None)
            .ok()?;
        target.BeginDraw();
        target.Clear(Some(&color_f(look.background)));
        draw(&graphics, &target, &brush);
        target.EndDraw(None, None).ok()?;
        to_icon(&graphics, &pixels)
    }
}

/// `space`, a finished picture of a space's window, in the middle of
/// `size` pixels of wallpaper. Needs COM on this thread (for WIC).
pub(crate) fn render_space_preview(
    size: (u32, u32),
    space: Option<&Icon>,
    look: PreviewLook,
) -> Option<Icon> {
    on_background(size, look, |_, target, brush| {
        let (width, height) = (size.0 as f32, size.1 as f32);
        let ground = rect_f(0.0, 0.0, width, height);
        let radius = MONITOR_RADIUS * look.scale();
        // SAFETY: `on_background` has begun drawing on `target`, whose brush
        // this is; the bitmap outlives the call that draws it.
        unsafe {
            fill_rounded(target, brush, ground, radius, look.wallpaper());
            let Some(space) = space else {
                return;
            };
            let Some(bitmap) = upload_icon(target, space) else {
                return;
            };
            let (wide, high) = (space.width() as f32, space.height() as f32);
            // Whole pixels keep its text and lines sharp.
            let left = ((width - wide) / 2.0).round();
            let top = ((height - high) / 2.0).round();
            target.DrawBitmap(
                &bitmap,
                Some(&rect_f(left, top, left + wide, top + high)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
            );
        }
    })
}

/// `shapes` of `scene` fitted into `size` pixels, opaque. Needs COM on this
/// thread (for WIC).
pub(crate) fn render_desktop_preview(
    size: (u32, u32),
    scene: &DesktopScene,
    shapes: &[PreviewShape],
    look: PreviewLook,
) -> Option<Icon> {
    let scale = look.scale();
    let margin = (MARGIN as f32 * scale).round() as i32;
    let area = Rect::new(0, 0, size.0 as i32, size.1 as i32).inset(margin);
    let place = scene.fit(area);
    let wallpaper = look.wallpaper();
    let (glass, ink) = if look.dark {
        (
            Color::rgba(0x20, 0x20, 0x20, 0xB4),
            Color::rgb(0xF2, 0xF2, 0xF2),
        )
    } else {
        (
            Color::rgba(0xFF, 0xFF, 0xFF, 0xC8),
            Color::rgb(0x1A, 0x1A, 0x1A),
        )
    };
    let on_accent = if look.accent.luminance() > 0.35 {
        Color::rgb(0x1A, 0x1A, 0x1A)
    } else {
        Color::rgb(0xFF, 0xFF, 0xFF)
    };
    on_background(size, look, |graphics, target, brush| {
        let Some(place) = place else {
            return;
        };
        let text = graphics.text_at(look.dpi);
        // SAFETY: `on_background` has begun drawing on `target`, whose brush
        // this is.
        unsafe {
            let edges = |rect: Rect| {
                let rect = place(rect);
                rect_f(
                    rect.x as f32,
                    rect.y as f32,
                    rect.right() as f32,
                    rect.bottom() as f32,
                )
            };
            for shape in shapes {
                match shape {
                    PreviewShape::Monitor(rect) => {
                        let bounds = inset(edges(*rect), scale);
                        fill_rounded(target, brush, bounds, MONITOR_RADIUS * scale, wallpaper);
                    }
                    PreviewShape::Icon(cell) => {
                        let cell = edges(*cell);
                        let (cell_w, cell_h) = (cell.right - cell.left, cell.bottom - cell.top);
                        let side = (cell_w * ICON_SHARE).max(2.0);
                        let left = cell.left + (cell_w - side) / 2.0;
                        let top = cell.top + cell_h * 0.12;
                        let bounds = rect_f(left, top, left + side, top + side);
                        let white = Color::rgba(0xFF, 0xFF, 0xFF, 0xD0);
                        fill_rounded(target, brush, bounds, side / 5.0, white);
                    }
                    PreviewShape::Space { rect, title } | PreviewShape::New { rect, title } => {
                        let new = matches!(shape, PreviewShape::New { .. });
                        let bounds = inset(edges(*rect), 0.5);
                        let radius = SPACE_RADIUS * scale;
                        fill_rounded(target, brush, bounds, radius, glass);
                        let bar = (TITLE_HEIGHT * scale).min(bounds.bottom - bounds.top);
                        let bar = rect_f(bounds.left, bounds.top, bounds.right, bounds.top + bar);
                        if new {
                            fill_rounded(target, brush, bar, radius, look.accent);
                        }
                        brush.SetColor(&color_f(if new {
                            look.accent
                        } else {
                            ink.with_alpha(0x60)
                        }));
                        let outline = D2D1_ROUNDED_RECT {
                            rect: bounds,
                            radiusX: radius,
                            radiusY: radius,
                        };
                        let stroke = if new { 1.5 * scale } else { scale };
                        target.DrawRoundedRectangle(&outline, brush, stroke, None);
                        if bounds.right - bounds.left >= TITLE_MIN_WIDTH * scale {
                            let title: Vec<u16> = title.encode_utf16().collect();
                            let pad = 5.0 * scale;
                            let line = rect_f(bar.left + pad, bar.top, bar.right - pad, bar.bottom);
                            let color = if new { on_accent } else { ink };
                            draw_text(
                                target,
                                brush,
                                &title,
                                &text.details_format,
                                line,
                                color,
                                None,
                            );
                        }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use plinth_core::cleanup::{CleanupDestination, CleanupKind, CleanupPlan, CleanupReview};
    use plinth_core::review::{Review, ReviewLayout, ReviewStage};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    use super::*;

    fn review(layout: ReviewLayout) -> CleanupReview {
        let desktop = std::path::Path::new(r"C:\Users\me\Desktop");
        let files = ["a.png", "b.txt", "c.mp3", "d.mp4"].map(|name| desktop.join(name));
        let destinations = CleanupKind::ALL.map(|kind| CleanupDestination {
            kind,
            folder: format!(r"D:\{}", kind.name()).into(),
            lens: None,
        });
        let icons = (0..6)
            .map(|row| Rect::new(0, row * 104, 76, 100))
            .zip(
                files
                    .iter()
                    .cloned()
                    .chain([desktop.join("x.lnk"), desktop.join("y.lnk")]),
            )
            .collect();
        CleanupReview {
            plan: CleanupPlan::new(&files, &destinations, |_| false),
            stage: ReviewStage {
                scene: DesktopScene {
                    monitors: vec![Rect::new(0, 0, 1920, 1080)],
                    work: Rect::new(0, 0, 1920, 1032),
                    scale: 1.0,
                    spaces: vec![(Rect::new(1500, 700, 380, 300), "Work".into())],
                    icons,
                },
                layout,
            },
        }
    }

    const LOOK: PreviewLook = PreviewLook {
        dpi: 96,
        dark: true,
        background: Color::rgb(0x2B, 0x2B, 0x2B),
        accent: Color::rgb(0x4C, 0xC2, 0xFF),
    };

    fn preview(layout: ReviewLayout) -> Icon {
        // SAFETY: initialising COM for this test thread, as WIC needs.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let review = review(layout);
        render_desktop_preview((440, 280), &review.stage.scene, &review.shapes(), LOOK)
            .expect("preview")
    }

    #[test]
    fn the_preview_is_opaque_and_each_layout_draws_its_own() {
        let drawn: Vec<Icon> = ReviewLayout::ALL.into_iter().map(preview).collect();
        for (index, picture) in drawn.iter().enumerate() {
            assert_eq!((picture.width(), picture.height()), (440, 280));
            assert!(
                picture
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[3] == 255)
            );
            for other in &drawn[index + 1..] {
                assert!(picture.pixels() != other.pixels());
            }
        }
    }

    #[test]
    fn the_space_sits_in_the_middle_of_the_wallpaper_at_its_own_size() {
        // SAFETY: as above.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let red = [0u8, 0, 0xFF, 0xFF].repeat(20 * 10);
        let space = Icon::new(20, 10, red.into_boxed_slice());
        let reds = |picture: &Icon| -> Vec<(usize, usize)> {
            let pixels = picture.pixels().as_chunks::<4>().0.iter().enumerate();
            let red = pixels.filter(|(_, pixel)| **pixel == [0, 0, 0xFF, 0xFF]);
            red.map(|(index, _)| (index % 60, index / 60)).collect()
        };
        let picture = render_space_preview((60, 40), Some(&space), LOOK).unwrap();
        let drawn = reds(&picture);
        assert_eq!(drawn.len(), 20 * 10);
        assert_eq!((drawn[0], drawn[199]), ((20, 15), (39, 24)));
        let empty = render_space_preview((60, 40), None, LOOK).unwrap();
        assert!(reds(&empty).is_empty(), "only wallpaper");
    }

    #[test]
    fn a_scene_without_monitors_draws_only_the_background() {
        // SAFETY: as above.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let picture =
            render_desktop_preview((40, 30), &DesktopScene::default(), &[], LOOK).unwrap();
        let first = &picture.pixels()[..4];
        assert!(
            picture
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel == first)
        );
    }
}
