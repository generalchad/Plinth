//! How a space window's edge is drawn; decided by the window from its style
//! and placement.

use plinth_core::geometry::Point;
use plinth_core::theme::Backdrop;

/// How a space window's edge is drawn; decided by the window from its style
/// and placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PaintFrame {
    /// Desktop-hosted windows get no per-pixel alpha; paint them opaque.
    pub opaque: bool,
    /// Space backdrop material, used by the painter for Acrylic grain and Mica
    /// wallpaper rendering.
    pub backdrop: Backdrop,
    /// Resolved dark/light mode for luminosity stabilization on Acrylic/Mica.
    pub dark: bool,
    /// Whether the window renders through Windows.UI.Composition.
    pub composed: bool,
    /// Offscreen snapshot hint: bake the blurred desktop wallpaper behind
    /// Acrylic/Blur so a layered overlay retains its blur while animating.
    pub bake_blur: bool,
    /// Window top-left origin in desktop coordinates, for sampling Mica wallpapers.
    pub screen_origin: Point,
    /// Corner radius the painter rounds the body to; 0 when DWM rounds the
    /// window or the corners are square.
    pub radius: i32,
    /// The radius of the window's visible corners, in window pixels, which
    /// the border and the highlight follow. It can differ from `radius`:
    /// where DWM rounds the window, the body is not rounded but the outlines
    /// follow DWM's corners.
    pub outline_radius: f32,
    pub border: Option<BorderStroke>,
    /// The settings window's highlight outline's level, 0 (off) to 1 (full).
    /// The space window fills it from its own fade.
    pub highlight: f32,
    /// Whole-space hover opacity (0.1..=1.0) applied by D2D on non-composition
    /// windows; composition spaces apply opacity on their root visual instead
    /// and pass 1.0 here.
    pub opacity: f32,
    /// Title bar opacity (0.0..=1.0) for `OnHover` smooth title reveal
    /// (ROADMAP F-28, D64).
    pub title_opacity: f32,
}

/// The border a painter draws, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BorderStroke {
    pub width: f32,
}
