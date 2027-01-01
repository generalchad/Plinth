//! Animation effect packs (ROADMAP D12, D46): a declarative [`Recipe`] and
//! [`Pace`] in one `.plinth-effect.toml` file so users can share custom
//! transitions without native code.

use std::ffi::OsStr;
use std::path::Path;

use plinth_core::animation::{Pace, PlayEffect, Recipe, is_safe_effect_file_name};
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::pack::{self, PackHeader, PackKind};

/// The effect-pack file format this build writes.
pub const FORMAT: u32 = 1;

/// One shared animation effect: pack header, pacing, and declarative recipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectFile {
    #[serde(flatten)]
    pub header: PackHeader,
    pub pace: Pace,
    pub recipe: Recipe,
}

impl Default for EffectFile {
    fn default() -> Self {
        Self {
            header: PackHeader {
                format: FORMAT,
                ..PackHeader::default()
            },
            pace: Pace::default(),
            recipe: Recipe::default(),
        }
    }
}

/// One loaded `.plinth-effect.toml` pack from the `effects` folder, pairing
/// its on-disk file name (stored by animation settings) with its parsed data.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectPack {
    /// File name on disk (for example `pixel-sweep.plinth-effect.toml`).
    pub file_name: String,
    pub file: EffectFile,
}

impl EffectPack {
    pub fn name(&self) -> &str {
        &self.file.header.name
    }

    pub fn matches_file(&self, file_name: &str) -> bool {
        self.file_name.eq_ignore_ascii_case(file_name)
    }

    pub fn play_effect(&self) -> PlayEffect {
        PlayEffect::Custom {
            recipe: self.file.recipe,
            pace: self.file.pace,
        }
    }
}

impl EffectFile {
    /// An effect named `name` holding `recipe` at normal pace, in this build's
    /// format.
    pub fn new(name: impl Into<String>, recipe: Recipe) -> Self {
        let mut effect = Self {
            recipe,
            ..Self::default()
        };
        effect.header.name = name.into();
        effect
    }

    /// Reads and clamps the effect pack at `path`. A newer `format` loads with
    /// a warning, oversized files are refused before parsing, overlong header
    /// strings are cut, and out-of-range pace/recipe numbers are clamped.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let effect: Self = pack::parse(path, PackKind::Effect)?;
        effect.header.warn_if_newer(path, FORMAT);
        Ok(Self {
            header: effect.header.clamped(),
            pace: effect.pace.clamped(),
            recipe: effect.recipe.clamped(),
        })
    }

    /// Writes the effect pack at `path`, creating its parent directory.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        pack::save(self, path, PackKind::Effect)
    }

    /// Every valid `.plinth-effect.toml` file directly in `dir`, sorted by
    /// display name without case. Bad or oversized files are skipped with a
    /// warning so one broken pack never hides the rest.
    pub fn list(dir: &Path) -> Vec<EffectPack> {
        pack::list(dir, PackKind::Effect)
            .into_iter()
            .filter_map(|listed| {
                let file_name = listed.path.file_name().and_then(OsStr::to_str)?;
                if !is_safe_effect_file_name(file_name) {
                    tracing::warn!(
                        path = %listed.path.display(),
                        "skipping effect file with unsupported file name"
                    );
                    return None;
                }
                match Self::load(&listed.path) {
                    Ok(effect) => Some(EffectPack {
                        file_name: file_name.to_owned(),
                        file: Self {
                            header: listed.header,
                            ..effect
                        },
                    }),
                    Err(error) => {
                        tracing::warn!(
                            %error,
                            path = %listed.path.display(),
                            "could not load an effect file"
                        );
                        None
                    }
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::animation::{
        Curve, GRADIENT_FEATHER_RANGE, MaskMotion, PACE_STRETCH_RANGE, Ramp, RectMotion,
    };

    fn effect_path(dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
        dir.path().join(name)
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = effect_path(&dir, "sweep.plinth-effect.toml");
        let mut effect = EffectFile::new(
            "Sweep",
            Recipe {
                rect: RectMotion::Fly,
                opacity: Ramp {
                    from: 0.0,
                    to: 1.0,
                    start: 0.0,
                    end: 0.6,
                    curve: Curve::Smooth,
                },
                mask: MaskMotion::Gradient { feather: 0.3 },
                pixelate: Some(Ramp {
                    from: 1.0,
                    to: 0.0,
                    start: 0.0,
                    end: 0.8,
                    curve: Curve::Linear,
                }),
            },
        );
        effect.header.author = Some("me".to_owned());
        effect.pace = Pace {
            stretch_percent: 140,
            curve: Curve::Kindle,
        };
        effect.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with("format = 1\nname = \"Sweep\"\n"),
            "pack header comes first:\n{text}"
        );
        assert_eq!(EffectFile::load(&path).unwrap(), effect);
    }

    #[test]
    fn missing_fields_default_and_out_of_range_values_clamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = effect_path(&dir, "clamped.plinth-effect.toml");
        std::fs::write(
            &path,
            r#"
name = "Clamped"
extra = true

[pace]
stretch_percent = 999
curve = "unknown_curve"

[recipe]
rect = "unknown_rect"

[recipe.opacity]
from = -5.0
to = 9.0
start = 0.8
end = 0.2

[recipe.mask]
kind = "gradient"
feather = 0.0
"#,
        )
        .unwrap();
        let loaded = EffectFile::load(&path).unwrap();
        assert_eq!(loaded.pace.stretch_percent, PACE_STRETCH_RANGE.1);
        assert_eq!(loaded.pace.curve, Curve::default());
        assert_eq!(loaded.recipe.rect, RectMotion::Rest);
        assert_eq!(loaded.recipe.opacity.from, 0.0);
        assert_eq!(loaded.recipe.opacity.to, 1.0);
        assert_eq!(
            (loaded.recipe.opacity.start, loaded.recipe.opacity.end),
            (0.8, 0.8)
        );
        assert_eq!(
            loaded.recipe.mask,
            MaskMotion::Gradient {
                feather: GRADIENT_FEATHER_RANGE.0
            }
        );
    }

    #[test]
    fn list_loads_valid_packs_skips_broken_ones_and_keeps_file_names() {
        let dir = tempfile::tempdir().unwrap();
        EffectFile::new("Zebra", Recipe::default())
            .save(&dir.path().join("z-effect.plinth-effect.toml"))
            .unwrap();
        EffectFile::new("apple", Recipe::default())
            .save(&dir.path().join("a-effect.plinth-effect.toml"))
            .unwrap();
        std::fs::write(
            dir.path().join("broken.plinth-effect.toml"),
            "name = \"Broken\"\n[pace]\nstretch_percent = \"fast\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("nameless.plinth-effect.toml"),
            "[recipe]\nrect = \"roll\"\n",
        )
        .unwrap();

        let listed = EffectFile::list(dir.path());
        let names: Vec<(&str, &str)> = listed
            .iter()
            .map(|pack| (pack.name(), pack.file_name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("apple", "a-effect.plinth-effect.toml"),
                ("nameless", "nameless.plinth-effect.toml"),
                ("Zebra", "z-effect.plinth-effect.toml"),
            ]
        );
        assert!(listed[1].file.recipe.is_fold_compatible());
        assert!(listed[0].matches_file("A-EFFECT.PLINTH-EFFECT.TOML"));
    }
}
