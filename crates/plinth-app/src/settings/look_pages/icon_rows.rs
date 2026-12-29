//! Settings rows of the Icons & labels page: what items look like (`Theme`)
//! and how far apart they are (`GridSpec`).

use plinth_core::theme::ICON_TINT_STRENGTH_RANGE;
use plinth_core::{IconTint, SpaceLook};

use super::ids::field;
use super::setting::{Control, Setting};
use super::tables::{ICON_TINTS, LABEL_LINES_OPTIONS, LABEL_SHADOW_OPTIONS, PRESETS};
use super::*;

/// Only `Custom` edits the icon size directly.
pub(super) const ICON_SIZE: Setting<SpaceLook> = Setting {
    id: field::ICON_SIZE,
    label: "Icon size (%)",
    effect: FieldEffect::Layout,
    enabled: |look, _| look.theme.preset == Preset::Custom,
    control: Control::Range {
        range: (ICON_SIZE_RANGE.0 as i32, ICON_SIZE_RANGE.1 as i32),
        get: |look, _| look.theme.effective_icon_size().into(),
        set: |look, value, _| look.theme.icon_size = value as u8,
        suffix: "%",
        editable: true,
        marks: &[
            (ICON_SIZE_RANGE.0 as i32, "Small"),
            (100, "Default"),
            (ICON_SIZE_RANGE.1 as i32, "Large"),
        ],
    },
};

pub(super) const ICON_TINT: Setting<SpaceLook> = Setting {
    id: field::ICON_TINT,
    label: "Icon tint",
    effect: FieldEffect::Appearance,
    enabled: |_, _| true,
    control: Control::Choice {
        options: || labels(&ICON_TINTS),
        get: |look, _| index_of(&ICON_TINTS, look.theme.icon_tint),
        set: |look, index, _| look.theme.icon_tint = ICON_TINTS[index].0,
    },
};

pub(super) const ICON_TINT_COLOR: Setting<SpaceLook> = Setting {
    id: field::ICON_TINT_COLOR,
    label: "Icon tint color",
    effect: FieldEffect::Appearance,
    enabled: |look, _| look.theme.icon_tint == IconTint::Color,
    control: Control::Color {
        get: |look, _| look.theme.icon_tint_color,
        set: |look, color, _| look.theme.icon_tint_color = color.with_alpha(255),
    },
};

pub(super) const ICON_TINT_STRENGTH: Setting<SpaceLook> = Setting {
    id: field::ICON_TINT_STRENGTH,
    label: "Icon tint strength",
    effect: FieldEffect::Appearance,
    enabled: |look, _| look.theme.icon_tint != IconTint::Off,
    control: Control::Range {
        range: (
            ICON_TINT_STRENGTH_RANGE.0 as i32,
            ICON_TINT_STRENGTH_RANGE.1 as i32,
        ),
        get: |look, _| look.theme.icon_tint_strength.into(),
        set: |look, value, _| look.theme.icon_tint_strength = value as u8,
        suffix: "%",
        editable: false,
        marks: &[],
    },
};

/// Matching Explorer's display also takes its icon size and spacing, so the
/// grid re-flows rather than only restyling.
pub(super) const PRESET: Setting<SpaceLook> = Setting {
    id: field::PRESET,
    label: "Item preset",
    effect: FieldEffect::Layout,
    enabled: |_, _| true,
    control: Control::Choice {
        options: || labels(&PRESETS),
        get: |look, _| index_of(&PRESETS, look.theme.preset),
        set: |look, index, _| {
            let next = PRESETS[index].0;
            if next == Preset::Custom
                && let Some((icon, gap, padding)) = look.theme.preset.fixed_metrics()
            {
                look.theme.icon_size = icon;
                look.gap = gap;
                look.padding = padding;
            }
            look.theme.preset = next;
        },
    },
};

/// Only `Custom` edits the icon spacing directly.
pub(super) const GRID_GAP: Setting<SpaceLook> = Setting {
    id: field::GRID_GAP,
    label: "Icon spacing",
    effect: FieldEffect::Layout,
    enabled: |look, _| look.theme.preset == Preset::Custom,
    control: Control::Range {
        range: GAP_RANGE,
        get: |look, _| {
            look.theme
                .preset
                .fixed_metrics()
                .map_or(look.gap, |(_, gap, _)| gap)
        },
        set: |look, value, _| look.gap = value,
        suffix: " px",
        editable: false,
        marks: &[],
    },
};

/// Only `Custom` edits the edge padding directly.
pub(super) const GRID_PADDING: Setting<SpaceLook> = Setting {
    id: field::GRID_PADDING,
    label: "Edge padding",
    effect: FieldEffect::Layout,
    enabled: |look, _| look.theme.preset == Preset::Custom,
    control: Control::Range {
        range: GAP_RANGE,
        get: |look, _| {
            look.theme
                .preset
                .fixed_metrics()
                .map_or(look.padding, |(_, _, padding)| padding)
        },
        set: |look, value, _| look.padding = value,
        suffix: " px",
        editable: false,
        marks: &[],
    },
};

/// A stored count outside one or two lines shows as the nearer.
pub(super) const LABEL_LINES: Setting<SpaceLook> = Setting {
    id: field::LABEL_LINES,
    label: "Label lines",
    effect: FieldEffect::Appearance,
    enabled: |_, _| true,
    control: Control::Choice {
        options: || labels(&LABEL_LINES_OPTIONS),
        get: |look, _| index_of(&LABEL_LINES_OPTIONS, look.theme.label_lines.clamp(1, 2)),
        set: |look, index, _| look.theme.label_lines = LABEL_LINES_OPTIONS[index].0,
    },
};

pub(super) const LABEL_SIZE: Setting<SpaceLook> = Setting {
    id: field::LABEL_SIZE,
    label: "Label size",
    effect: FieldEffect::Appearance,
    enabled: |_, _| true,
    control: Control::Range {
        range: (LABEL_SIZE_RANGE.0 as i32, LABEL_SIZE_RANGE.1 as i32),
        get: |look, _| look.theme.label_size.into(),
        set: |look, value, _| look.theme.label_size = value as u8,
        suffix: "%",
        editable: false,
        marks: &[],
    },
};

pub(super) const LABEL_SHADOW: Setting<SpaceLook> = Setting {
    id: field::LABEL_SHADOW,
    label: "Label shadow",
    effect: FieldEffect::Appearance,
    enabled: |_, _| true,
    control: Control::Choice {
        options: || labels(&LABEL_SHADOW_OPTIONS),
        get: |look, _| index_of(&LABEL_SHADOW_OPTIONS, look.theme.label_shadow),
        set: |look, index, _| look.theme.label_shadow = LABEL_SHADOW_OPTIONS[index].0,
    },
};

pub(super) const OVERLAY_SIZE: Setting<SpaceLook> = Setting {
    id: field::OVERLAY_SIZE,
    label: "Shortcut overlay size (%)",
    effect: FieldEffect::Appearance,
    enabled: |_, _| true,
    control: Control::Range {
        range: (OVERLAY_SIZE_RANGE.0 as i32, OVERLAY_SIZE_RANGE.1 as i32),
        get: |look, _| look.theme.overlay_size.into(),
        set: |look, value, _| look.theme.overlay_size = value as u8,
        suffix: "%",
        editable: true,
        marks: &[
            (OVERLAY_SIZE_RANGE.0 as i32, "Small"),
            (OVERLAY_SIZE_DEFAULT as i32, "Default"),
            (OVERLAY_SIZE_RANGE.1 as i32, "Explorer"),
        ],
    },
};
