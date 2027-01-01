//! Declarative animation recipes and playback target (ROADMAP D12): pure data
//! shared by built-in recipe effects and user `.plinth-effect.toml` packs.

use serde::{Deserialize, Serialize};

use super::{AutoEdge, Curve, Effect, EffectOption, Pace};
use crate::lenient::known_or_default;

/// Inclusive range and default of `MaskMotion::Gradient`'s feather width.
pub const GRADIENT_FEATHER_RANGE: (f32, f32) = (0.01, 1.0);
pub const GRADIENT_FEATHER_DEFAULT: f32 = 0.25;

fn default_gradient_feather() -> f32 {
    GRADIENT_FEATHER_DEFAULT
}

fn clamp_unit(value: f32, nan_fallback: f32) -> f32 {
    if value.is_nan() {
        nan_fallback
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// How a recipe moves or crops the space's window rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RectMotion {
    /// The window stays at its full rect.
    #[default]
    Rest,
    /// Interpolates between the rolled/folded rect and the full rect.
    Roll,
    /// Travels from beyond the chosen monitor work-area edge, clipped to it.
    Fly,
}

/// How a recipe masks the space's pixels across the transition.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MaskMotion {
    /// Soft alpha edge sweeping across from the chosen side.
    Gradient {
        #[serde(default = "default_gradient_feather")]
        feather: f32,
    },
    /// No mask; also the fallback when a newer build adds an unknown mask kind.
    #[default]
    #[serde(other)]
    None,
}

impl MaskMotion {
    pub fn clamped(self) -> Self {
        match self {
            Self::None => Self::None,
            Self::Gradient { feather } => Self::Gradient {
                feather: if feather.is_nan() {
                    GRADIENT_FEATHER_DEFAULT
                } else {
                    feather.clamp(GRADIENT_FEATHER_RANGE.0, GRADIENT_FEATHER_RANGE.1)
                },
            },
        }
    }
}

/// A value that interpolates from `from` to `to` across the shown-progress
/// window `start..=end` using `curve`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ramp {
    pub from: f32,
    pub to: f32,
    pub start: f32,
    pub end: f32,
    #[serde(deserialize_with = "known_or_default")]
    pub curve: Curve,
}

impl Default for Ramp {
    fn default() -> Self {
        Self::constant(1.0)
    }
}

impl Ramp {
    pub(super) const fn new(from: f32, to: f32, start: f32, end: f32, curve: Curve) -> Self {
        Self {
            from,
            to,
            start,
            end,
            curve,
        }
    }

    pub(super) const fn constant(value: f32) -> Self {
        Self::new(value, value, 0.0, 1.0, Curve::Linear)
    }

    /// Clamps endpoints and progress bounds into `0.0..=1.0`, substituting
    /// `nan_fallback` for NaN endpoint values.
    pub fn clamped(self, nan_fallback: f32) -> Self {
        let start = clamp_unit(self.start, 0.0);
        let end = clamp_unit(self.end, 1.0).max(start);
        Self {
            from: clamp_unit(self.from, nan_fallback),
            to: clamp_unit(self.to, nan_fallback),
            start,
            end,
            curve: self.curve,
        }
    }

    /// Evaluates the ramp at shown progress `progress` (`0.0` gone, `1.0` whole).
    pub fn eval(self, progress: f32) -> f32 {
        let local = if self.end <= self.start {
            if progress >= self.end { 1.0 } else { 0.0 }
        } else {
            ((progress - self.start) / (self.end - self.start)).clamp(0.0, 1.0)
        };
        let eased = self.curve.apply(local);
        self.from + (self.to - self.from) * eased
    }
}

/// A declarative transition recipe describing rect motion, opacity, mask, and
/// optional pixelation strength (scaled by `Detail`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    #[serde(deserialize_with = "known_or_default")]
    pub rect: RectMotion,
    pub opacity: Ramp,
    pub mask: MaskMotion,
    pub pixelate: Option<Ramp>,
}

impl Default for Recipe {
    fn default() -> Self {
        Self::REST
    }
}

impl Recipe {
    pub(super) const REST: Self = Self {
        rect: RectMotion::Rest,
        opacity: Ramp::constant(1.0),
        mask: MaskMotion::None,
        pixelate: None,
    };

    pub fn clamped(self) -> Self {
        Self {
            rect: self.rect,
            opacity: self.opacity.clamped(1.0),
            mask: self.mask.clamped(),
            pixelate: self.pixelate.map(|ramp| ramp.clamped(0.0)),
        }
    }

    /// Where `Edge::Auto` resolves for this recipe: nearest work-area edge for
    /// `Fly`, otherwise top.
    pub fn auto_edge(&self) -> AutoEdge {
        match self.rect {
            RectMotion::Fly => AutoEdge::Nearest,
            RectMotion::Rest | RectMotion::Roll => AutoEdge::Top,
        }
    }

    /// Whether this recipe responds to `option`.
    pub fn uses(&self, option: EffectOption) -> bool {
        match option {
            EffectOption::Detail => self.pixelate.is_some(),
            EffectOption::Direction => {
                matches!(self.rect, RectMotion::Roll | RectMotion::Fly)
                    || matches!(self.mask, MaskMotion::Gradient { .. })
            }
        }
    }

    /// Whether this recipe collapses cleanly onto the title bar (`RectMotion::Roll`)
    /// without hiding it when folded, so Fold can offer it (ROADMAP D12).
    pub fn is_fold_compatible(&self) -> bool {
        self.rect == RectMotion::Roll
            && matches!(self.mask, MaskMotion::None)
            && self.opacity.eval(0.0) > 0.0
    }
}

/// What the platform plays for a transition: a built-in [`Effect`] or a
/// declarative [`Recipe`] and [`Pace`] loaded from an effect pack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayEffect {
    Builtin(Effect),
    Custom { recipe: Recipe, pace: Pace },
}

impl From<Effect> for PlayEffect {
    fn from(effect: Effect) -> Self {
        Self::Builtin(effect)
    }
}

impl PlayEffect {
    pub fn is_none(self) -> bool {
        matches!(self, Self::Builtin(Effect::None))
    }

    pub fn pace(self) -> Pace {
        match self {
            Self::Builtin(effect) => effect.spec().pace,
            Self::Custom { pace, .. } => pace,
        }
    }

    pub fn auto_edge(self) -> AutoEdge {
        match self {
            Self::Builtin(effect) => effect.spec().auto_edge,
            Self::Custom { recipe, .. } => recipe.auto_edge(),
        }
    }

    pub fn recipe(self) -> Option<Recipe> {
        match self {
            Self::Builtin(effect) => effect.spec().recipe,
            Self::Custom { recipe, .. } => Some(recipe),
        }
    }

    pub fn builtin(self) -> Option<Effect> {
        match self {
            Self::Builtin(effect) => Some(effect),
            Self::Custom { .. } => None,
        }
    }
}
