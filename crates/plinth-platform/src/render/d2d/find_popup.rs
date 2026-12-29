//! Paints the Find anything global search pop-up (`render::find_popup`):
//! an input box with caret/selection and a ranked list of matching items.

use plinth_core::theme::ControlStyle;

use super::frame::{draw_bevel_3d, draw_window_frame, fill_body_shape};
use super::*;
use crate::render::BASE_DPI;
use crate::render::find_popup::{FindPopup, FindPopupLayout};

const CORNER_RADIUS: f32 = 6.0;
const INPUT_PAD_X: f32 = 10.0;
const ROW_PAD_X: f32 = 10.0;
const SPACE_COL_WIDTH: f32 = 150.0;
const PLACEHOLDER: &str = "Find items across all spaces\u{2026}";
const EMPTY_TEXT: &str = "No matching items";

#[derive(Default)]
pub(crate) struct FindPopupPainter {
    canvas: HwndCanvas,
}

impl FindPopupPainter {
    pub(crate) fn paint(
        &mut self,
        hwnd: HWND,
        popup: &FindPopup,
        hovered: Option<usize>,
        scale: f32,
    ) -> Result<(), PlatformError> {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: BeginPaint/EndPaint bracket the paint for this window.
        unsafe { BeginPaint(hwnd, &mut ps) };
        let result = self.render(hwnd, popup, hovered, scale);
        // SAFETY: matches the BeginPaint above.
        unsafe {
            let _ = EndPaint(hwnd, &ps);
        }
        result
    }

    fn render(
        &mut self,
        hwnd: HWND,
        popup: &FindPopup,
        hovered: Option<usize>,
        scale: f32,
    ) -> Result<(), PlatformError> {
        let graphics = graphics()?;
        let text_formats = graphics.text_at(BASE_DPI);
        let (target, brush) = self.canvas.ensure(&graphics, hwnd)?;
        let show_empty = popup.rows.is_empty() && !popup.query.trim().is_empty();
        let layout = FindPopupLayout::for_popup(popup.rows.len(), show_empty);
        let whole = rect_f(0.0, 0.0, layout.width as f32, layout.height as f32);
        let dwm_frame = popup.style.dwm_draws_frame();
        let radius = if dwm_frame {
            0.0
        } else {
            popup.style.corner_radius.max(0) as f32
        };

        // SAFETY: all calls are on live COM objects owned by this painter,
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
                popup.style.corner_rounding,
                popup.tint,
            );

            // Search input box.
            let input_rect = to_rect_f(layout.input);
            fill_rounded(
                &target,
                &brush,
                input_rect,
                CORNER_RADIUS,
                popup.hover.fade(95),
            );
            brush.SetColor(&color_f(popup.border));
            target.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: input_rect,
                    radiusX: CORNER_RADIUS,
                    radiusY: CORNER_RADIUS,
                },
                &brush,
                1.0,
                None,
            );

            let inner_input = rect_f(
                input_rect.left + INPUT_PAD_X,
                input_rect.top,
                (input_rect.right - INPUT_PAD_X).max(input_rect.left + INPUT_PAD_X),
                input_rect.bottom,
            );
            let input_format = &text_formats.edit_format;
            if popup.query.is_empty() {
                let placeholder: Vec<u16> = PLACEHOLDER.encode_utf16().collect();
                draw_text(
                    &target,
                    &brush,
                    &placeholder,
                    input_format,
                    inner_input,
                    popup.muted,
                    None,
                );
                if popup.caret_visible {
                    brush.SetColor(&color_f(popup.text));
                    target.DrawLine(
                        Vector2::new(inner_input.left, inner_input.top + 8.0),
                        Vector2::new(inner_input.left, inner_input.bottom - 8.0),
                        &brush,
                        1.5,
                        None,
                    );
                }
            } else {
                let query_u16: Vec<u16> = popup.query.encode_utf16().collect();
                let caret_u16 = popup.query[..popup.caret.min(popup.query.len())]
                    .encode_utf16()
                    .count() as u32;
                let anchor_u16 = popup.query[..popup.anchor.min(popup.query.len())]
                    .encode_utf16()
                    .count() as u32;
                let (sel_start, sel_end) = if caret_u16 <= anchor_u16 {
                    (caret_u16, anchor_u16)
                } else {
                    (anchor_u16, caret_u16)
                };
                if let Ok(dwrite_layout) = text_formats.dwrite.CreateTextLayout(
                    &query_u16,
                    input_format,
                    f32::MAX,
                    (inner_input.bottom - inner_input.top).max(1.0),
                ) {
                    let (mut cx, mut cy, mut hm) =
                        (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
                    let _ = dwrite_layout
                        .HitTestTextPosition(caret_u16, false, &mut cx, &mut cy, &mut hm);
                    let avail = (inner_input.right - inner_input.left).max(1.0);
                    let scroll_x = (cx - (avail - 2.0)).max(0.0);
                    let text_left = inner_input.left - scroll_x;
                    target.PushAxisAlignedClip(&inner_input, D2D1_ANTIALIAS_MODE_ALIASED);
                    if sel_start < sel_end {
                        let (mut sx, mut sy, mut hm) =
                            (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
                        let (mut ex, mut ey, mut em) =
                            (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
                        if dwrite_layout
                            .HitTestTextPosition(sel_start, false, &mut sx, &mut sy, &mut hm)
                            .is_ok()
                            && dwrite_layout
                                .HitTestTextPosition(sel_end, false, &mut ex, &mut ey, &mut em)
                                .is_ok()
                        {
                            let sel_rect = rect_f(
                                text_left + sx,
                                inner_input.top + 6.0,
                                text_left + ex,
                                inner_input.bottom - 6.0,
                            );
                            brush.SetColor(&color_f(popup.selected_fill));
                            target.FillRectangle(&sel_rect, &brush);
                        }
                    }
                    brush.SetColor(&color_f(popup.text));
                    target.DrawTextLayout(
                        Vector2::new(text_left, inner_input.top),
                        &dwrite_layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                    if popup.caret_visible {
                        let x = (text_left + cx).clamp(inner_input.left, inner_input.right - 1.0);
                        brush.SetColor(&color_f(popup.text));
                        target.DrawLine(
                            Vector2::new(x, inner_input.top + 8.0),
                            Vector2::new(x, inner_input.bottom - 8.0),
                            &brush,
                            1.5,
                            None,
                        );
                    }
                    target.PopAxisAlignedClip();
                }
            }

            // Results list.
            for (index, (row, rect)) in popup.rows.iter().zip(&layout.rows).enumerate() {
                let row_f = to_rect_f(*rect);
                if row.selected {
                    fill_rounded(&target, &brush, row_f, CORNER_RADIUS, popup.selected_fill);
                } else if hovered == Some(index) {
                    fill_rounded(&target, &brush, row_f, CORNER_RADIUS, popup.hover);
                }
                let space_left =
                    (row_f.right - ROW_PAD_X - SPACE_COL_WIDTH).max(row_f.left + ROW_PAD_X);
                let label_rect = rect_f(
                    row_f.left + ROW_PAD_X,
                    row_f.top,
                    (space_left - 8.0).max(row_f.left + ROW_PAD_X),
                    row_f.bottom,
                );
                let space_rect = rect_f(
                    space_left,
                    row_f.top,
                    (row_f.right - ROW_PAD_X).max(space_left),
                    row_f.bottom,
                );
                let label_u16: Vec<u16> = row.label.encode_utf16().collect();
                let space_u16: Vec<u16> = row.space_title.encode_utf16().collect();
                draw_text(
                    &target,
                    &brush,
                    &label_u16,
                    &text_formats.details_format,
                    label_rect,
                    popup.text,
                    None,
                );
                draw_text(
                    &target,
                    &brush,
                    &space_u16,
                    &text_formats.details_right_format,
                    space_rect,
                    popup.muted,
                    None,
                );
            }

            if let Some(empty_rect) = layout.empty_state {
                let empty_u16: Vec<u16> = EMPTY_TEXT.encode_utf16().collect();
                draw_text(
                    &target,
                    &brush,
                    &empty_u16,
                    &text_formats.details_format,
                    rect_f(
                        empty_rect.x as f32 + ROW_PAD_X,
                        empty_rect.y as f32,
                        empty_rect.right() as f32 - ROW_PAD_X,
                        empty_rect.bottom() as f32,
                    ),
                    popup.muted,
                    None,
                );
            }

            if !dwm_frame && popup.style.border {
                draw_window_frame(
                    &target,
                    &brush,
                    whole,
                    radius,
                    Some(popup.style.border_width.max(1) as f32),
                    popup.style,
                    popup.border,
                );
            }
            if popup.style.control_style == ControlStyle::Classic {
                draw_bevel_3d(&target, &brush, whole, true);
            }
            target.EndDraw(None, None)
        };
        if let Err(error) = end {
            if error.code() == D2DERR_RECREATE_TARGET {
                tracing::debug!("direct2d target lost; recreating on next paint");
                self.canvas.release(hwnd);
                return Ok(());
            }
            return Err(error.into());
        }
        Ok(())
    }
}
