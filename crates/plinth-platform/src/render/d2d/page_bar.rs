//! Paints the floating desktop page switcher bar (`render::page_bar`): a
//! translucent rounded bar with previous/next chevrons and clickable page
//! pills. Reuses the zoom bar's DirectWrite text formats.

use plinth_core::theme::ControlStyle;

use super::frame::{draw_bevel_3d, draw_window_frame, fill_body_shape};
use super::graphics::ZoomFormats;
use super::*;
use crate::input::PageBarAction;
use crate::render::page_bar::{PageBar, PageBarLayout};

/// Segoe Fluent Icons / Segoe MDL2 Assets "ChevronLeft" and "ChevronRight".
/// https://learn.microsoft.com/en-us/windows/apps/design/style/segoe-fluent-icons-font
const PREV_GLYPH: &[u16] = &[0xE76B];
const NEXT_GLYPH: &[u16] = &[0xE76C];
/// ASCII fallback when neither icon font is installed.
const PREV_TEXT: &[u16] = &[b'<' as u16];
const NEXT_TEXT: &[u16] = &[b'>' as u16];
const HOVER_RADIUS: f32 = 4.0;

#[derive(Default)]
pub(crate) struct PageBarPainter {
    canvas: HwndCanvas,
}

impl PageBarPainter {
    /// Paints `bar` during `WM_PAINT`. `labels` holds pre-encoded UTF-16 page
    /// names matching `bar.pages` so painting allocates nothing.
    pub(crate) fn paint(
        &mut self,
        hwnd: HWND,
        bar: &PageBar,
        labels: &[Vec<u16>],
        layout: &PageBarLayout,
        hovered: Option<PageBarAction>,
        scale: f32,
    ) -> Result<(), PlatformError> {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: BeginPaint/EndPaint bracket painting for this window; the
        // render target draws to the same HWND in between.
        unsafe { BeginPaint(hwnd, &mut ps) };
        let result = self.render(hwnd, bar, labels, layout, hovered, scale);
        // SAFETY: matches the BeginPaint above.
        unsafe {
            let _ = EndPaint(hwnd, &ps);
        }
        result
    }

    fn render(
        &mut self,
        hwnd: HWND,
        bar: &PageBar,
        labels: &[Vec<u16>],
        layout: &PageBarLayout,
        hovered: Option<PageBarAction>,
        scale: f32,
    ) -> Result<(), PlatformError> {
        let graphics = graphics()?;
        let formats = graphics.zoom_formats_for(None);
        let (target, brush) = self.canvas.ensure(&graphics, hwnd)?;
        let whole = rect_f(0.0, 0.0, layout.width as f32, layout.height as f32);
        let dwm_frame = bar.style.dwm_draws_frame();
        let radius = if dwm_frame {
            0.0
        } else {
            bar.style.corner_radius.max(0) as f32
        };

        // SAFETY: all calls operate on live COM objects owned by this painter
        // between BeginDraw and EndDraw on the UI thread.
        let end = unsafe {
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(Some(&color_f(Color::TRANSPARENT)));
            target.SetTransform(&Matrix3x2::scale(scale, scale));
            fill_body_shape(
                &target,
                &brush,
                whole,
                radius,
                bar.style.corner_rounding,
                bar.tint,
            );
            draw_arrow(
                &formats,
                &target,
                &brush,
                bar,
                layout.prev,
                PageBarAction::Prev,
                hovered,
            );
            for &(id, page_index, pill_rect) in &layout.pills {
                let is_active = bar.pages.get(page_index).is_some_and(|p| p.active);
                let is_hovered = hovered == Some(PageBarAction::Select(id));
                let text = labels.get(page_index).map(Vec::as_slice).unwrap_or(&[]);
                draw_pill(
                    &formats, &target, &brush, bar, pill_rect, text, is_active, is_hovered,
                );
            }
            draw_arrow(
                &formats,
                &target,
                &brush,
                bar,
                layout.next,
                PageBarAction::Next,
                hovered,
            );
            if !dwm_frame && bar.style.border {
                draw_window_frame(
                    &target,
                    &brush,
                    whole,
                    radius,
                    Some(bar.style.border_width.max(1) as f32),
                    bar.style,
                    bar.border,
                );
            }
            target.EndDraw(None, None)
        };
        if let Err(error) = end {
            if error.code() == D2DERR_RECREATE_TARGET {
                tracing::debug!("direct2d target lost on page bar; recreating on next paint");
                self.canvas.release(hwnd);
                return Ok(());
            }
            return Err(error.into());
        }
        Ok(())
    }
}

fn button_radius(style: ControlStyle) -> f32 {
    match style {
        ControlStyle::Flat | ControlStyle::Classic => 0.0,
        ControlStyle::Aero | ControlStyle::Luna => 2.0,
        ControlStyle::Fluent => HOVER_RADIUS,
    }
}

unsafe fn draw_arrow(
    formats: &ZoomFormats,
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    bar: &PageBar,
    rect: Rect,
    action: PageBarAction,
    hovered: Option<PageBarAction>,
) {
    let rect_f = to_rect_f(rect);
    let is_hovered = hovered == Some(action);
    let (glyph, format) = match (action, &formats.glyph) {
        (PageBarAction::Prev, Some(g)) => (PREV_GLYPH, g),
        (PageBarAction::Next, Some(g)) => (NEXT_GLYPH, g),
        (PageBarAction::Prev, None) => (PREV_TEXT, &formats.label),
        (PageBarAction::Next, None) => (NEXT_TEXT, &formats.label),
        (PageBarAction::Select(_), _) => return,
    };
    let control = bar.style.control_style;
    // SAFETY: caller is inside BeginDraw/EndDraw.
    unsafe {
        if control == ControlStyle::Classic {
            draw_bevel_3d(target, brush, inset(rect_f, 1.0), is_hovered);
        } else if is_hovered {
            fill_rounded(target, brush, rect_f, button_radius(control), bar.hover);
        }
        draw_text(target, brush, glyph, format, rect_f, bar.text, None);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_pill(
    formats: &ZoomFormats,
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    bar: &PageBar,
    rect: Rect,
    text: &[u16],
    is_active: bool,
    is_hovered: bool,
) {
    let rect_f = to_rect_f(rect);
    let control = bar.style.control_style;
    // SAFETY: caller is inside BeginDraw/EndDraw.
    unsafe {
        if control == ControlStyle::Classic {
            draw_bevel_3d(target, brush, inset(rect_f, 1.0), is_active || is_hovered);
        } else if is_active {
            fill_rounded(
                target,
                brush,
                rect_f,
                button_radius(control),
                bar.active_fill,
            );
        } else if is_hovered {
            fill_rounded(target, brush, rect_f, button_radius(control), bar.hover);
        }
        draw_text(
            target,
            brush,
            text,
            &formats.label,
            inset(rect_f, 2.0),
            bar.text,
            None,
        );
    }
}
