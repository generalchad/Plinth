//! The title bar's drawing: the icon, the title text or rename box, a
//! grouped space's tabs, and the lock glyph at the right.

use plinth_core::Rect;
use plinth_core::space::DEFAULT_TITLE_HEIGHT;
use plinth_core::theme::{
    Color, ControlStyle, FrameStyle, TitleAlignment, TitleBarStyle, TitleTextEffect,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows_numerics::Vector2;

use super::breadcrumbs::underlined_title_layout;
use super::edit::draw_edit_title;
use super::frame::{draw_aero_glass_title, draw_bevel_3d, fill_body_shape, fill_linear_gradient};
use super::geometry::{color_f, draw_text, fill_rounded, inset, rect_f, to_rect_f};
use super::privacy::draw_name;
use super::{DrawContext, Painter, PreparedScene};
use crate::render::{SpaceScene, TitlePicture};

/// The title text's inset from the left edge, at 96 DPI, when the space has
/// no icon.
const TITLE_INSET: f32 = 12.0;
/// The gap between the title icon and the text, at 96 DPI: 6 px at the 28 px
/// title, so it scales with the bar like the icon does.
const TITLE_ICON_GAP: f32 = 6.0;
/// Segoe Fluent Icons / Segoe MDL2 Assets "Lock" glyph.
/// https://learn.microsoft.com/en-us/windows/apps/design/style/segoe-fluent-icons-font
const LOCK_GLYPH: &[u16] = &[0xE72E];
/// Segoe Fluent Icons / Segoe MDL2 Assets "Back" glyph, in both fonts.
const BACK_GLYPH: &[u16] = &[0xE72B];
/// Segoe Fluent Icons / Segoe MDL2 Assets "Add" glyph, in both fonts: the
/// placeholder of a space with no icon while its title is renamed.
const ADD_GLYPH: &[u16] = &[0xE710];
/// Segoe Fluent Icons / Segoe MDL2 Assets chevron glyphs for the fold button.
const FOLD_UP_GLYPH: &[u16] = &[0xE70E];
const FOLD_DOWN_GLYPH: &[u16] = &[0xE70D];
/// The mark where a dragged title would land, at 96 DPI on the default bar:
/// its width, and its gap from the bar's top and bottom.
const DROP_MARK_WIDTH: f32 = 2.0;
const DROP_MARK_INSET: f32 = 4.0;
/// A title tab's pill corners, as a share of its height.
const TAB_PILL_ROUNDING: f32 = 0.3;
/// The lock glyph's alpha, and its gap from the title bar's right edge.
const LOCK_ALPHA: u8 = 170;
const LOCK_MARGIN: f32 = 4.0;
/// The least alpha of the backing a flashing lock glyph is drawn on, so a
/// translucent title fill never lets what is beneath show through.
const FLASH_BACKING_ALPHA: u8 = 235;
const FOLD_IDLE_ALPHA: u8 = 210;

/// Where a title bar's parts go, in the space's coordinates. Pure, so the
/// layout is tested apart from the drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TitleLayout {
    /// The title text's box, or the rename box's.
    text: D2D_RECT_F,
    /// The lock glyph's square at the right, when the space is locked.
    lock: Option<D2D_RECT_F>,
}

impl TitleLayout {
    /// The layout of a title bar `width` by `height`, with a fold chevron
    /// starting at `fold_left` (`None` when hidden), a title icon or Back
    /// button ending at `icon_right` (`None` when the space has neither), and
    /// an inline filter box starting at `filter_left` (`None` when absent or
    /// replacing the title), and a flashing lock glyph starting at
    /// `flash_left` (`None` when none shows), which the title text stops short
    /// of.
    fn new(
        width: f32,
        height: f32,
        locked: bool,
        fold_left: Option<f32>,
        icon_right: Option<f32>,
        filter_left: Option<f32>,
        flash_left: Option<f32>,
    ) -> Self {
        let scale = height / DEFAULT_TITLE_HEIGHT as f32;
        let lock_width = if locked { height } else { 0.0 };
        let left = match icon_right {
            Some(right) => right + TITLE_ICON_GAP * scale,
            None => TITLE_INSET,
        };
        let mut right_limit = fold_left.map_or(width - TITLE_INSET - lock_width, |fl| {
            fl - TITLE_INSET * 0.5
        });
        if let Some(filter_x) = filter_left {
            right_limit = right_limit.min(filter_x - TITLE_ICON_GAP * scale);
        }
        if let Some(flash_x) = flash_left {
            right_limit = right_limit.min(flash_x - TITLE_ICON_GAP * scale);
        }
        let text_right = right_limit.max(left);
        let lock_right = width - LOCK_MARGIN;
        Self {
            text: rect_f(left, 0.0, text_right, height),
            lock: locked.then(|| rect_f(lock_right - lock_width, 0.0, lock_right, height)),
        }
    }
}

/// Public wrapper around `TitleLayout::new` so breadcrumb hit-testing uses
/// the exact same title text box geometry as painting.
pub fn title_text_rect(
    width: f32,
    height: f32,
    locked: bool,
    fold_left: Option<f32>,
    icon_right: Option<f32>,
    filter_left: Option<f32>,
    flash_left: Option<f32>,
) -> Rect {
    let r = TitleLayout::new(
        width,
        height,
        locked,
        fold_left,
        icon_right,
        filter_left,
        flash_left,
    )
    .text;
    let left = r.left.floor() as i32;
    let top = r.top.floor() as i32;
    let right = r.right.ceil() as i32;
    let bottom = r.bottom.ceil() as i32;
    Rect::new(left, top, (right - left).max(0), (bottom - top).max(0))
}

/// Whether a flashing lock glyph is drawn on a backing: it can cover title
/// tabs or a filter box that replaces the title, unless the space is locked
/// and the glyph sits where those already leave room.
fn flash_needs_backing(locked: bool, has_tabs: bool, filter_replaces_title: bool) -> bool {
    !locked && (has_tabs || filter_replaces_title)
}

/// The backing of a flashing lock glyph: the title bar's fill, made opaque
/// enough to read over what it covers.
fn flash_backing_fill(title_fill: Color) -> Color {
    title_fill.with_alpha(title_fill.a.max(FLASH_BACKING_ALPHA))
}

/// Paints the title bar backdrop (solid, flat, gradient, or Aero glass) clipped
/// to the space's top corners, plus an optional 1 px bottom divider.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
pub(super) unsafe fn draw_title_background(
    ctx: DrawContext,
    scene: &SpaceScene,
    whole: D2D_RECT_F,
    radius: f32,
    title_height: f32,
) {
    let DrawContext { target, brush, .. } = ctx;
    let width = whole.right - whole.left;
    let bar_h = title_height.min(whole.bottom - whole.top).max(0.0);
    if bar_h <= 0.0 || width <= 0.0 {
        return;
    }
    let bar_rect = if scene.style.frame_style == FrameStyle::Bevel3D {
        rect_f(
            whole.left + 3.0,
            whole.top + 3.0,
            (whole.right - 3.0).max(whole.left + 3.0),
            (whole.top + bar_h - 2.0).max(whole.top + 3.0),
        )
    } else {
        rect_f(whole.left, whole.top, whole.right, whole.top + bar_h)
    };
    // SAFETY: caller is inside BeginDraw/EndDraw.
    unsafe {
        target.PushAxisAlignedClip(&bar_rect, D2D1_ANTIALIAS_MODE_ALIASED);
        match scene.style.title_bar_style {
            TitleBarStyle::Shaded | TitleBarStyle::Solid => {
                fill_body_shape(
                    target,
                    brush,
                    whole,
                    radius,
                    scene.style.corner_rounding,
                    scene.title_fill,
                );
            }
            TitleBarStyle::HorizontalGradient => {
                fill_linear_gradient(
                    target,
                    brush,
                    Vector2::new(bar_rect.left, bar_rect.top),
                    Vector2::new(bar_rect.right, bar_rect.top),
                    &[(0.0, scene.title_fill), (1.0, scene.title_fill_end)],
                    bar_rect,
                );
            }
            TitleBarStyle::VerticalGradient => {
                let top_highlight = scene.title_fill.mix_rgb(Color::rgb(255, 255, 255), 55);
                fill_linear_gradient(
                    target,
                    brush,
                    Vector2::new(bar_rect.left, bar_rect.top),
                    Vector2::new(bar_rect.left, bar_rect.bottom),
                    &[
                        (0.0, top_highlight),
                        (0.16, scene.title_fill),
                        (0.85, scene.title_fill_end),
                        (1.0, scene.title_fill),
                    ],
                    bar_rect,
                );
            }
            TitleBarStyle::AeroGlass => {
                draw_aero_glass_title(
                    target,
                    brush,
                    bar_rect,
                    scene.title_fill,
                    scene.title_fill_end,
                );
            }
        }
        target.PopAxisAlignedClip();
        if scene.style.title_divider && !scene.folded {
            let y = (whole.top + bar_h - 0.5).max(whole.top);
            brush.SetColor(&color_f(scene.border.with_alpha(140)));
            target.DrawLine(
                Vector2::new(whole.left, y),
                Vector2::new(whole.right, y),
                brush,
                1.0,
                None,
            );
        }
    }
}

/// Draws the title bar's icon (once its image is ready), the title text or
/// rename box, and the lock glyph. A grouped space draws its tabs, with its
/// own icon and title in the active one. A title Privacy mode hides is drawn
/// as bars.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
pub(super) unsafe fn draw_title(
    painter: &mut Painter,
    ctx: DrawContext,
    prepared: &PreparedScene,
    width: f32,
    title_height: f32,
) {
    let DrawContext {
        text: formats,
        target,
        brush,
        ..
    } = ctx;
    let scene = &prepared.scene;
    let title_icon = scene.title_icon.as_ref();
    let has_picture = title_icon.is_some_and(|title| title.picture.is_some());
    let active_filter = (!scene.folded && scene.editing.is_none())
        .then_some(scene.filter_bar.as_ref())
        .flatten();
    let layout = TitleLayout::new(
        width,
        title_height,
        scene.locked,
        scene.fold_button.map(|button| button.rect.x as f32),
        // The icon sits after the Back button, so the text follows whichever
        // is drawn last; an icon still loading leaves the button's edge.
        title_icon
            .map(|title| title.rect.right())
            .or(scene.back_button.map(Rect::right))
            .map(|right| right as f32),
        active_filter
            .filter(|bar| !bar.replaces_title)
            .map(|bar| bar.rect.x as f32),
        scene.lock_flash.map(|flash| flash.x as f32),
    );
    let tabs = scene.title_tabs.as_ref();
    let active_tab = tabs.and_then(crate::render::TitleTabs::active);
    let active_text_color = active_tab.map_or(scene.title_text, |tab| tab.text_color);
    let text = active_tab.map_or(layout.text, |tab| to_rect_f(tab.text));
    // SAFETY: caller is inside BeginDraw/EndDraw.
    unsafe {
        if scene.title_drop.is_some() {
            brush.SetColor(&color_f(scene.hover_fill));
            target.FillRectangle(&rect_f(0.0, 0.0, width, title_height), brush);
        }
        if let (Some(back), Some(format)) = (scene.back_button, &formats.glyph_format) {
            brush.SetColor(&color_f(scene.title_text));
            target.DrawText(
                BACK_GLYPH,
                format,
                &rect_f(
                    back.x as f32,
                    back.y as f32,
                    back.right() as f32,
                    back.bottom() as f32,
                ),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        if let Some(tabs) = tabs {
            target.PushAxisAlignedClip(&to_rect_f(tabs.bar), D2D1_ANTIALIAS_MODE_ALIASED);
            draw_title_tabs(painter, ctx, prepared, tabs);
        }
        if let Some(title) = title_icon {
            draw_picture(
                painter,
                ctx,
                title.picture.as_ref(),
                title.rect,
                active_text_color,
            );
        }
        if let Some(title) = title_icon.filter(|title| title.button) {
            draw_title_icon_button(ctx, prepared, title, has_picture);
        }
        if scene.editing.is_some() {
            draw_edit_title(ctx, prepared);
        } else if !active_filter.is_some_and(|bar| bar.replaces_title) {
            let title_format = if scene.style.title_alignment == TitleAlignment::Center
                && tabs.is_none()
                && active_filter.is_none()
            {
                &formats.title_center_format
            } else {
                &formats.title_format
            };
            let (title_owned, hovered_ranges) = if scene.title_keeps_end {
                let centered = scene.style.title_alignment == TitleAlignment::Center
                    && tabs.is_none()
                    && active_filter.is_none();
                let room = (text.right - text.left).max(0.0);
                let kept = painter.title_keeping_end(
                    &formats.dwrite,
                    title_format,
                    &prepared.title,
                    room,
                    title_height,
                );
                let owned = if !scene.masked.titles && scene.hovered_breadcrumb.is_some() {
                    Some(kept.to_vec())
                } else {
                    None
                };
                if let (Some(depth), Some(_)) = (scene.hovered_breadcrumb, owned.as_ref()) {
                    let tr = Rect::new(
                        text.left.floor() as i32,
                        text.top.floor() as i32,
                        room.ceil() as i32,
                        (text.bottom - text.top).ceil().max(0.0) as i32,
                    );
                    let ranges =
                        painter.hovered_breadcrumb_ranges(" \u{203A} ", room, tr, centered, depth);
                    (owned, ranges)
                } else {
                    (owned, Vec::new())
                }
            } else {
                (None, Vec::new())
            };
            let title: &[u16] = if let Some(ref owned) = title_owned {
                owned.as_slice()
            } else if scene.title_keeps_end {
                painter.title_keeping_end(
                    &formats.dwrite,
                    title_format,
                    &prepared.title,
                    (text.right - text.left).max(0.0),
                    title_height,
                )
            } else {
                &prepared.title
            };
            match scene.style.title_text_effect {
                TitleTextEffect::DropShadow => {
                    draw_text(
                        target,
                        brush,
                        title,
                        title_format,
                        rect_f(
                            text.left + 1.0,
                            text.top + 1.0,
                            text.right + 1.0,
                            text.bottom + 1.0,
                        ),
                        Color::rgba(0, 0, 0, 175),
                        None,
                    );
                }
                TitleTextEffect::GlassGlow => {
                    let outer = Color::rgba(255, 255, 255, 48);
                    for (dx, dy) in [(-2.0, -1.0), (2.0, -1.0), (-2.0, 1.0), (2.0, 1.0)] {
                        draw_text(
                            target,
                            brush,
                            title,
                            title_format,
                            rect_f(
                                text.left + dx,
                                text.top + dy,
                                text.right + dx,
                                text.bottom + dy,
                            ),
                            outer,
                            None,
                        );
                    }
                    let inner = Color::rgba(255, 255, 255, 115);
                    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                        draw_text(
                            target,
                            brush,
                            title,
                            title_format,
                            rect_f(
                                text.left + dx,
                                text.top + dy,
                                text.right + dx,
                                text.bottom + dy,
                            ),
                            inner,
                            None,
                        );
                    }
                }
                TitleTextEffect::None => {}
            }
            let fallback_shadow = if scene.style.title_text_effect == TitleTextEffect::None {
                scene.text_shadow
            } else {
                None
            };
            if !hovered_ranges.is_empty()
                && let Some(layout) = underlined_title_layout(
                    &formats.dwrite,
                    title_format,
                    title,
                    text.right - text.left,
                    text.bottom - text.top,
                    &hovered_ranges,
                )
            {
                if let Some(shadow) = fallback_shadow {
                    draw_text(
                        target,
                        brush,
                        title,
                        title_format,
                        rect_f(
                            text.left + 1.0,
                            text.top + 1.0,
                            text.right + 1.0,
                            text.bottom + 1.0,
                        ),
                        shadow,
                        None,
                    );
                }
                brush.SetColor(&color_f(active_text_color));
                target.DrawTextLayout(
                    Vector2::new(text.left, text.top),
                    &layout,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            } else {
                draw_name(
                    ctx,
                    scene.masked.titles,
                    title,
                    title_format,
                    text,
                    active_text_color,
                    fallback_shadow,
                );
            }
        }
        if tabs.is_some() {
            target.PopAxisAlignedClip();
        }
        if let Some(bar) = active_filter {
            painter.draw_filter_bar(ctx, prepared, bar);
        }
        if let (Some(button), Some(format)) = (scene.fold_button, &formats.glyph_format) {
            let rect = rect_f(
                button.rect.x as f32,
                button.rect.y as f32,
                button.rect.right() as f32,
                button.rect.bottom() as f32,
            );
            if button.hovered {
                let radius = (rect.bottom - rect.top) * 0.2;
                brush.SetColor(&color_f(scene.hover_fill));
                target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: radius,
                        radiusY: radius,
                    },
                    brush,
                );
            }
            let alpha = if button.hovered { 255 } else { FOLD_IDLE_ALPHA };
            let glyph = if button.folded {
                FOLD_DOWN_GLYPH
            } else {
                FOLD_UP_GLYPH
            };
            brush.SetColor(&color_f(scene.title_text.fade(alpha)));
            target.DrawText(
                glyph,
                format,
                &rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        // A flash is the permanent glyph at full strength when the space is
        // locked, so one glyph is drawn either way.
        let lock = match (scene.lock_flash, layout.lock) {
            (Some(flash), _) => Some((to_rect_f(flash), 255)),
            (None, Some(lock)) => Some((lock, LOCK_ALPHA)),
            (None, None) => None,
        };
        if let (Some((lock, alpha)), Some(format)) = (lock, &formats.glyph_format) {
            if flash_needs_backing(
                scene.locked,
                tabs.is_some(),
                active_filter.is_some_and(|bar| bar.replaces_title),
            ) {
                fill_rounded(
                    target,
                    brush,
                    lock,
                    (lock.bottom - lock.top) * TAB_PILL_ROUNDING,
                    flash_backing_fill(scene.title_fill),
                );
            }
            brush.SetColor(&color_f(scene.title_text.fade(alpha)));
            target.DrawText(
                LOCK_GLYPH,
                format,
                &lock,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        if let Some(mark) = scene.title_drop {
            let scale = title_height / DEFAULT_TITLE_HEIGHT as f32;
            let half = DROP_MARK_WIDTH * scale / 2.0;
            let inset = DROP_MARK_INSET * scale;
            let x = mark as f32;
            fill_rounded(
                target,
                brush,
                rect_f(x - half, inset, x + half, title_height - inset),
                half,
                scene.check_fill,
            );
        }
    }
}

/// Draws a title icon's `picture` in `rect`: an image's pixels, or a symbol
/// in the glyph font and `color`. Nothing while the picture is not ready.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
unsafe fn draw_picture(
    painter: &mut Painter,
    ctx: DrawContext,
    picture: Option<&TitlePicture>,
    rect: Rect,
    color: Color,
) {
    let DrawContext {
        text: formats,
        target,
        brush,
        ..
    } = ctx;
    // SAFETY: caller is inside BeginDraw/EndDraw.
    unsafe {
        match picture {
            Some(TitlePicture::Image(icon)) => {
                if let Some(bitmap) = painter.bitmap_for(target, icon) {
                    target.DrawBitmap(
                        &bitmap,
                        Some(&to_rect_f(rect)),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            }
            Some(TitlePicture::Symbol(symbol)) => {
                if let Some(format) = &formats.glyph_format {
                    brush.SetColor(&color_f(color));
                    target.DrawText(
                        std::slice::from_ref(symbol),
                        format,
                        &to_rect_f(rect),
                        brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
            None => {}
        }
    }
}

/// Draws a grouped space's tabs: the active one's pill in its member's tint,
/// a hovered one's in the hover fill, and every other tab's icon and label.
/// The active tab's icon and label are the title's, drawn after under the
/// same `tabs.bar` clip.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`, with `tabs.bar`
/// clipped by the caller.
unsafe fn draw_title_tabs(
    painter: &mut Painter,
    ctx: DrawContext,
    prepared: &PreparedScene,
    tabs: &crate::render::TitleTabs,
) {
    let DrawContext {
        text: formats,
        target,
        brush,
        ..
    } = ctx;
    let scene = &prepared.scene;
    // SAFETY: caller is inside BeginDraw/EndDraw and clipped to `tabs.bar`.
    unsafe {
        for (tab, label) in tabs.tabs.iter().zip(&prepared.title_tab_labels) {
            let pill = to_rect_f(tab.rect);
            let control = scene.style.control_style;
            let radius = match control {
                ControlStyle::Classic | ControlStyle::Flat => 0.0,
                ControlStyle::Aero | ControlStyle::Luna => 2.5,
                ControlStyle::Fluent => (pill.bottom - pill.top) * TAB_PILL_ROUNDING,
            };
            if control == ControlStyle::Classic {
                brush.SetColor(&color_f(tab.fill));
                target.FillRectangle(&pill, brush);
                draw_bevel_3d(target, brush, pill, tab.active);
                if tab.active {
                    continue;
                }
            } else if tab.active {
                fill_rounded(target, brush, pill, radius, tab.fill);
                if tab.border.a > 0 {
                    brush.SetColor(&color_f(tab.border));
                    target.DrawRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: inset(pill, 0.5),
                            radiusX: (radius - 0.5).max(0.0),
                            radiusY: (radius - 0.5).max(0.0),
                        },
                        brush,
                        1.0,
                        None,
                    );
                }
                continue;
            } else if tab.hovered {
                fill_rounded(target, brush, pill, radius, scene.hover_fill);
            }
            draw_picture(
                painter,
                ctx,
                tab.icon.as_ref(),
                tab.icon_rect,
                tab.text_color,
            );
            draw_name(
                ctx,
                scene.masked.titles,
                label,
                &formats.title_format,
                to_rect_f(tab.text),
                tab.text_color,
                scene.text_shadow,
            );
        }
    }
}

/// Draws the title icon as a button while the title is renamed (D16): the
/// hover fill behind it, and, for a space with no icon, a rounded outline with
/// Segoe Fluent's "Add" glyph where the picture would be.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
unsafe fn draw_title_icon_button(
    ctx: DrawContext,
    prepared: &PreparedScene,
    title: &crate::render::TitleIcon,
    has_picture: bool,
) {
    let DrawContext {
        text: formats,
        target,
        brush,
        ..
    } = ctx;
    let scene = &prepared.scene;
    let icon = rect_f(
        title.rect.x as f32,
        title.rect.y as f32,
        title.rect.right() as f32,
        title.rect.bottom() as f32,
    );
    let radius = (icon.bottom - icon.top) * 0.2;
    // SAFETY: caller is inside BeginDraw/EndDraw.
    unsafe {
        if title.hovered {
            brush.SetColor(&color_f(scene.hover_fill));
            target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: icon,
                    radiusX: radius,
                    radiusY: radius,
                },
                brush,
            );
        }
        if has_picture {
            return;
        }
        brush.SetColor(&color_f(scene.title_text.fade(90)));
        target.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: inset(icon, 0.5),
                radiusX: radius,
                radiusY: radius,
            },
            brush,
            1.0,
            None,
        );
        if let Some(format) = &formats.glyph_format {
            brush.SetColor(&color_f(scene.title_text.fade(160)));
            target.DrawText(
                ADD_GLYPH,
                format,
                &icon,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unlocked_title_spans_the_bar_inside_its_insets() {
        let layout = TitleLayout::new(240.0, 28.0, false, None, None, None, None);
        assert_eq!(
            layout.text,
            rect_f(TITLE_INSET, 0.0, 240.0 - TITLE_INSET, 28.0)
        );
        assert_eq!(layout.lock, None);
    }

    #[test]
    fn an_icon_pushes_the_title_past_its_gap() {
        // A 10 px inset and a 16 px icon: the text starts at 10 + 16 + 6.
        let layout = TitleLayout::new(240.0, 28.0, false, None, Some(26.0), None, None);
        assert_eq!(layout.text.left, 32.0);
        // A 42 px bar scales the gap like the icon.
        let scaled = TitleLayout::new(240.0, 42.0, false, None, Some(39.0), None, None);
        assert_eq!(scaled.text.left, 48.0);
    }

    #[test]
    fn a_locked_title_leaves_a_square_for_the_lock_at_the_right() {
        let layout = TitleLayout::new(240.0, 28.0, true, None, None, None, None);
        let lock = layout.lock.expect("a lock");
        assert_eq!(lock.right, 240.0 - LOCK_MARGIN);
        assert_eq!(lock.right - lock.left, 28.0, "square");
        assert_eq!(layout.text.right, 240.0 - TITLE_INSET - 28.0);
    }

    #[test]
    fn a_fold_button_reserves_space_and_never_inverts_narrow_bars() {
        let layout = TitleLayout::new(240.0, 28.0, false, Some(212.0), None, None, None);
        assert_eq!(layout.text.right, 212.0 - TITLE_INSET * 0.5);
        let narrow = TitleLayout::new(24.0, 28.0, true, Some(4.0), Some(18.0), None, None);
        assert!(narrow.text.right >= narrow.text.left);
    }

    #[test]
    fn a_narrow_title_never_turns_inside_out() {
        let layout = TitleLayout::new(20.0, 28.0, true, None, None, None, None);
        assert!(layout.text.right >= layout.text.left);
    }

    #[test]
    fn an_inline_filter_box_bounds_title_text_without_inverting() {
        let layout = TitleLayout::new(
            360.0,
            28.0,
            false,
            Some(334.0),
            Some(26.0),
            Some(190.0),
            None,
        );
        assert_eq!(layout.text.left, 32.0);
        assert_eq!(layout.text.right, 190.0 - TITLE_ICON_GAP);

        let tight = TitleLayout::new(100.0, 28.0, true, Some(40.0), Some(32.0), Some(20.0), None);
        assert!(tight.text.right >= tight.text.left);
    }

    #[test]
    fn a_flashing_lock_keeps_the_title_text_off_its_square() {
        // The flash starts at 200 on a 240 px bar; the text stops a gap before.
        let layout = TitleLayout::new(240.0, 28.0, false, None, None, None, Some(200.0));
        assert_eq!(layout.text.right, 200.0 - TITLE_ICON_GAP);
        assert_eq!(layout.lock, None, "the flash is not the permanent glyph");

        // The gap scales with the bar, like the filter box's.
        let scaled = TitleLayout::new(360.0, 42.0, false, None, None, None, Some(300.0));
        assert_eq!(scaled.text.right, 300.0 - TITLE_ICON_GAP * 1.5);
    }

    #[test]
    fn a_flash_never_widens_the_title_or_inverts_it() {
        // A flash right of the fold button's own limit changes nothing.
        let layout = TitleLayout::new(240.0, 28.0, false, Some(150.0), None, None, Some(200.0));
        assert_eq!(layout.text.right, 150.0 - TITLE_INSET * 0.5);

        // On a bar too narrow for the title, the text box stays right side out.
        let narrow = TitleLayout::new(40.0, 28.0, false, None, Some(26.0), None, Some(4.0));
        assert!(narrow.text.right >= narrow.text.left);
    }

    #[test]
    fn a_flash_on_a_locked_space_keeps_the_permanent_limit() {
        // The flash is exactly the permanent glyph's square, which the locked
        // layout already reserves with the wider inset.
        let plain = TitleLayout::new(240.0, 28.0, true, None, None, None, None);
        let lock = plain.lock.expect("a lock");
        let flashing = TitleLayout::new(240.0, 28.0, true, None, None, None, Some(lock.left));
        assert_eq!(flashing.text, plain.text);
        assert_eq!(flashing.lock, plain.lock);
    }

    #[test]
    fn only_a_flash_that_can_cover_something_gets_a_backing() {
        assert!(!flash_needs_backing(false, false, false), "plain title");
        assert!(flash_needs_backing(false, true, false), "over title tabs");
        assert!(flash_needs_backing(false, false, true), "over a filter box");
        assert!(
            !flash_needs_backing(true, true, true),
            "its own reserved square"
        );
    }

    #[test]
    fn the_backing_is_the_title_fill_made_opaque_enough_to_read() {
        let glass = Color::rgba(10, 20, 30, 40);
        assert_eq!(
            flash_backing_fill(glass),
            Color::rgba(10, 20, 30, FLASH_BACKING_ALPHA)
        );
        let solid = Color::rgb(10, 20, 30);
        assert_eq!(flash_backing_fill(solid), solid, "an opaque fill is kept");
    }
}
