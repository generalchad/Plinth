//! Direct2D painter for the interactive Desktop overview map overlay
//! (ROADMAP F-47, D67).

use plinth_core::geometry::Point;
use plinth_core::theme::ControlStyle;
use plinth_core::{
    OverviewHit, OverviewLayout, OverviewMonitorLayout, OverviewSpaceLayout, SpaceId,
};

use super::frame::{draw_bevel_3d, draw_window_frame, fill_body_shape};
use super::*;
use crate::render::BASE_DPI;
use crate::render::overview::OverviewPopup;

const MONITOR_RADIUS: f32 = 6.0;
const SPACE_RADIUS: f32 = 4.0;
const PILL_RADIUS: f32 = 4.0;
const TITLE_STR_OVERVIEW: &str = "Desktop overview";
const HINT_STR_UNLOCKED: &str = "Click to jump \u{00B7} Drag to move \u{00B7} Esc to close";
const HINT_STR_LOCKED: &str = "Desktop locked \u{00B7} Click to jump \u{00B7} Esc to close";
const PARKED_LABEL: &str = "Parked (disconnected monitors)";

#[derive(Default)]
pub(crate) struct OverviewPainter {
    canvas: HwndCanvas,
}

pub(crate) struct OverviewDrawState<'a> {
    pub(crate) popup: &'a OverviewPopup,
    pub(crate) layout: &'a OverviewLayout,
    pub(crate) hovered: OverviewHit,
    pub(crate) drag: Option<(SpaceId, Point)>,
    pub(crate) scale: f32,
}

struct DrawEnv<'a> {
    target: &'a ID2D1RenderTarget,
    brush: &'a ID2D1SolidColorBrush,
    formats: &'a TextFormats,
    popup: &'a OverviewPopup,
}

impl OverviewPainter {
    pub(crate) fn paint(
        &mut self,
        hwnd: HWND,
        state: &OverviewDrawState<'_>,
    ) -> Result<(), PlatformError> {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: BeginPaint/EndPaint bracket the paint for this live window.
        unsafe { BeginPaint(hwnd, &mut ps) };
        let result = self.render(hwnd, state);
        // SAFETY: matches the BeginPaint call above.
        unsafe {
            let _ = EndPaint(hwnd, &ps);
        }
        result
    }

    fn render(&mut self, hwnd: HWND, state: &OverviewDrawState<'_>) -> Result<(), PlatformError> {
        let graphics = graphics()?;
        let formats = graphics.text_at(BASE_DPI);
        let (target, brush) = self.canvas.ensure(&graphics, hwnd)?;
        let popup = state.popup;
        let layout = state.layout;
        let whole = rect_f(0.0, 0.0, layout.width as f32, layout.height as f32);
        let dwm_frame = popup.style.dwm_draws_frame();
        let radius = if dwm_frame {
            0.0
        } else {
            popup.style.corner_radius.max(0) as f32
        };

        let drag_target_monitor = state.drag.and_then(|(drag_id, delta)| {
            let mini = layout.space(drag_id)?;
            let center = mini.rect.offset(delta.x, delta.y).center();
            layout
                .monitors
                .iter()
                .position(|mon| mon.frame.contains(center))
        });

        let env = DrawEnv {
            target: &target,
            brush: &brush,
            formats: &formats,
            popup,
        };

        // SAFETY: all calls operate on live COM objects owned by this painter
        // between BeginDraw and EndDraw on the UI thread.
        let end = unsafe {
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(Some(&color_f(Color::TRANSPARENT)));
            target.SetTransform(&Matrix3x2::scale(state.scale, state.scale));

            fill_body_shape(
                &target,
                &brush,
                whole,
                radius,
                popup.style.corner_rounding,
                popup.tint,
            );

            draw_header(&env, layout.header);

            for (index, mon) in layout.monitors.iter().enumerate() {
                let drop_highlight = drag_target_monitor == Some(index);
                draw_monitor(&env, mon, state.hovered, drop_highlight);
            }

            if let Some(parked_header) = layout.parked_header {
                let label: Vec<u16> = PARKED_LABEL.encode_utf16().collect();
                draw_text(
                    &target,
                    &brush,
                    &label,
                    &formats.details_format,
                    to_rect_f(parked_header),
                    popup.muted,
                    None,
                );
            }
            if let Some(tray) = layout.parked_tray {
                let tray_bg = if popup.style.dark {
                    Color::rgba(0x14, 0x18, 0x1E, 140)
                } else {
                    Color::rgba(0xD8, 0xE2, 0xEC, 160)
                };
                let tray_rect = inset(to_rect_f(tray), -4.0);
                fill_rounded(&target, &brush, tray_rect, MONITOR_RADIUS, tray_bg);
            }

            for space_layout in &layout.spaces {
                let dragging_self = state
                    .drag
                    .is_some_and(|(drag_id, _)| drag_id == space_layout.id);
                draw_space_card(&env, space_layout, state.hovered, dragging_self, None);
            }

            if let Some((drag_id, delta)) = state.drag
                && (delta.x != 0 || delta.y != 0)
                && let Some(space_layout) = layout.space(drag_id)
            {
                draw_space_card(&env, space_layout, OverviewHit::None, false, Some(delta));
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
                tracing::debug!("direct2d target lost; recreating overview on next paint");
                self.canvas.release(hwnd);
                return Ok(());
            }
            return Err(error.into());
        }
        Ok(())
    }
}

unsafe fn draw_header(env: &DrawEnv<'_>, header: Rect) {
    let title: Vec<u16> = TITLE_STR_OVERVIEW.encode_utf16().collect();
    let hint_str = if env.popup.desktop_locked {
        HINT_STR_LOCKED
    } else {
        HINT_STR_UNLOCKED
    };
    let hint: Vec<u16> = hint_str.encode_utf16().collect();
    let header_f = to_rect_f(header);
    let title_w = 160.0f32.min((header_f.right - header_f.left) * 0.45);
    let title_rect = rect_f(
        header_f.left,
        header_f.top,
        header_f.left + title_w,
        header_f.bottom,
    );
    let hint_rect = rect_f(
        (header_f.left + title_w + 8.0).min(header_f.right),
        header_f.top,
        header_f.right,
        header_f.bottom,
    );
    // SAFETY: caller is between BeginDraw and EndDraw on `env.target`.
    unsafe {
        draw_text(
            env.target,
            env.brush,
            &title,
            &env.formats.title_format,
            title_rect,
            env.popup.text,
            None,
        );
        draw_text(
            env.target,
            env.brush,
            &hint,
            &env.formats.details_right_format,
            hint_rect,
            env.popup.muted,
            None,
        );
    }
}

unsafe fn draw_monitor(
    env: &DrawEnv<'_>,
    mon: &OverviewMonitorLayout,
    hovered: OverviewHit,
    drop_highlight: bool,
) {
    let frame_f = inset(to_rect_f(mon.frame), 1.5);
    let header_f = to_rect_f(mon.header);
    let bg = if env.popup.style.dark {
        Color::rgba(0x19, 0x2D, 0x45, 225)
    } else {
        Color::rgba(0xC2, 0xDA, 0xF0, 235)
    };
    let header_bg = if env.popup.style.dark {
        Color::rgba(0x10, 0x1A, 0x28, 220)
    } else {
        Color::rgba(0xEA, 0xF1, 0xF8, 230)
    };
    let outline_color = if drop_highlight {
        env.popup.accent
    } else if mon.primary {
        env.popup.border.with_alpha(200)
    } else {
        env.popup.border.with_alpha(120)
    };
    let outline_w = if drop_highlight { 2.0 } else { 1.0 };

    // SAFETY: caller is between BeginDraw and EndDraw on `env.target`.
    unsafe {
        fill_rounded(env.target, env.brush, frame_f, MONITOR_RADIUS, bg);
        env.target
            .PushAxisAlignedClip(&header_f, D2D1_ANTIALIAS_MODE_ALIASED);
        fill_rounded(env.target, env.brush, frame_f, MONITOR_RADIUS, header_bg);
        env.target.PopAxisAlignedClip();

        let pills_left = mon
            .page_pills
            .first()
            .map_or(header_f.right - 6.0, |pill| pill.rect.x as f32 - 6.0);
        let name_rect = rect_f(
            header_f.left + 8.0,
            header_f.top,
            pills_left.max(header_f.left + 8.0),
            header_f.bottom,
        );
        let name_u16: Vec<u16> = mon.name.encode_utf16().collect();
        draw_text(
            env.target,
            env.brush,
            &name_u16,
            &env.formats.details_format,
            name_rect,
            env.popup.text,
            None,
        );

        let on_accent = contrast_ink(env.popup.accent);
        for pill in &mon.page_pills {
            let pill_f = to_rect_f(pill.rect);
            let is_hovered = hovered
                == OverviewHit::PagePill {
                    monitor_index: pill.monitor_index,
                    page: pill.page,
                };
            let fill = if pill.active {
                env.popup.accent
            } else if is_hovered {
                env.popup.hover
            } else {
                env.popup.hover.fade(90)
            };
            fill_rounded(env.target, env.brush, pill_f, PILL_RADIUS, fill);
            let ink = if pill.active {
                on_accent
            } else {
                env.popup.text
            };
            let label_u16: Vec<u16> = pill.name.encode_utf16().collect();
            let text_box = inset(pill_f, 3.0);
            draw_text(
                env.target,
                env.brush,
                &label_u16,
                &env.formats.details_format,
                text_box,
                ink,
                None,
            );
        }

        env.brush.SetColor(&color_f(outline_color));
        env.target.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: frame_f,
                radiusX: MONITOR_RADIUS,
                radiusY: MONITOR_RADIUS,
            },
            env.brush,
            outline_w,
            None,
        );
    }
}

unsafe fn draw_space_card(
    env: &DrawEnv<'_>,
    slot: &OverviewSpaceLayout,
    hovered: OverviewHit,
    ghosted: bool,
    drag_offset: Option<Point>,
) {
    let Some(space) = env.popup.map.spaces.get(slot.space_index) else {
        return;
    };
    let rect = match drag_offset {
        Some(delta) => slot.rect.offset(delta.x, delta.y),
        None => slot.rect,
    };
    let bounds = to_rect_f(rect);
    let is_drag_ghost = drag_offset.is_some();
    let is_focused = !is_drag_ghost && env.popup.focused == Some(space.id);
    let is_hovered = !is_drag_ghost && hovered == OverviewHit::Space(space.id);

    let alpha_scale: u8 = if ghosted {
        110
    } else if is_drag_ghost {
        220
    } else {
        255
    };
    let card_fill = if env.popup.style.dark {
        Color::rgba(0x28, 0x2C, 0x34, 228)
    } else {
        Color::rgba(0xFF, 0xFF, 0xFF, 235)
    }
    .fade(alpha_scale);
    let header_bar_h = 15.0f32.min((bounds.bottom - bounds.top).max(1.0));
    let header_bar = rect_f(
        bounds.left,
        bounds.top,
        bounds.right,
        bounds.top + header_bar_h,
    );
    let bar_fill = if space.is_lens {
        env.popup
            .accent
            .with_alpha(if env.popup.style.dark { 150 } else { 130 })
    } else if space.folded {
        env.popup.selected_fill.with_alpha(150)
    } else {
        env.popup.hover.with_alpha(110)
    }
    .fade(alpha_scale);

    let border_color = if is_drag_ghost || is_focused {
        env.popup.accent
    } else if is_hovered {
        env.popup.text.with_alpha(175)
    } else {
        env.popup.border.with_alpha(150)
    }
    .fade(alpha_scale);
    let border_w = if is_drag_ghost || is_focused {
        2.0
    } else {
        1.0
    };

    // SAFETY: caller is between BeginDraw and EndDraw on `env.target`.
    unsafe {
        fill_rounded(env.target, env.brush, bounds, SPACE_RADIUS, card_fill);
        env.target
            .PushAxisAlignedClip(&header_bar, D2D1_ANTIALIAS_MODE_ALIASED);
        fill_rounded(env.target, env.brush, bounds, SPACE_RADIUS, bar_fill);
        env.target.PopAxisAlignedClip();

        if is_hovered {
            fill_rounded(
                env.target,
                env.brush,
                bounds,
                SPACE_RADIUS,
                env.popup.hover.fade(120),
            );
        }

        let badge = space_badge_text(space.folded, space.locked, space.tab_count);
        let card_w = bounds.right - bounds.left;
        let badge_w = if !badge.is_empty() && card_w >= 54.0 {
            (badge.chars().count() as f32 * 7.0 + 6.0).min(card_w * 0.4)
        } else {
            0.0
        };
        if card_w >= 26.0 {
            let title_rect = rect_f(
                bounds.left + 4.0,
                bounds.top,
                (bounds.right - 4.0 - badge_w).max(bounds.left + 4.0),
                if space.folded || (bounds.bottom - bounds.top) < 24.0 {
                    bounds.bottom
                } else {
                    bounds.top + header_bar_h
                },
            );
            let title_u16: Vec<u16> = space.title.encode_utf16().collect();
            draw_text(
                env.target,
                env.brush,
                &title_u16,
                &env.formats.details_format,
                title_rect,
                env.popup.text.fade(alpha_scale),
                None,
            );
            if badge_w > 0.0 {
                let badge_rect = rect_f(
                    bounds.right - 4.0 - badge_w,
                    bounds.top,
                    bounds.right - 4.0,
                    title_rect.bottom,
                );
                let badge_u16: Vec<u16> = badge.encode_utf16().collect();
                draw_text(
                    env.target,
                    env.brush,
                    &badge_u16,
                    &env.formats.details_right_format,
                    badge_rect,
                    env.popup.muted.fade(alpha_scale),
                    None,
                );
            }
        }

        env.brush.SetColor(&color_f(border_color));
        env.target.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: bounds,
                radiusX: SPACE_RADIUS,
                radiusY: SPACE_RADIUS,
            },
            env.brush,
            border_w,
            None,
        );
    }
}

fn space_badge_text(folded: bool, locked: bool, tab_count: usize) -> String {
    let mut parts = String::new();
    if tab_count > 1 {
        parts.push_str(&format!("{tab_count}t"));
    }
    if folded {
        if !parts.is_empty() {
            parts.push(' ');
        }
        parts.push('\u{25B4}');
    }
    if locked {
        if !parts.is_empty() {
            parts.push(' ');
        }
        parts.push('L');
    }
    parts
}

fn contrast_ink(bg: Color) -> Color {
    if bg.luminance() > 0.35 {
        Color::rgb(0x1A, 0x1A, 0x1A)
    } else {
        Color::rgb(0xFF, 0xFF, 0xFF)
    }
}
