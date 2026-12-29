//! Colour-scheme files (ROADMAP D46): a [`ColorScheme`] in one
//! `.plinth-colors.toml` pack file so users can save, load, and share only
//! colour choices without changing layout, backdrop, or chrome.

use std::path::Path;

use plinth_core::ColorScheme;
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::pack::{self, PackHeader, PackKind};

/// The colour-scheme file format this build writes.
pub const FORMAT: u32 = 1;

/// One shared colour scheme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorSchemeFile {
    #[serde(flatten)]
    pub header: PackHeader,
    pub colors: ColorScheme,
}

impl Default for ColorSchemeFile {
    fn default() -> Self {
        Self {
            header: PackHeader {
                format: FORMAT,
                ..PackHeader::default()
            },
            colors: ColorScheme::default(),
        }
    }
}

impl ColorSchemeFile {
    /// A colour scheme named `name` holding `colors`, in this build's format.
    pub fn new(name: impl Into<String>, colors: ColorScheme) -> Self {
        let mut scheme = Self {
            colors,
            ..Self::default()
        };
        scheme.header.name = name.into();
        scheme
    }

    /// Reads the colour scheme at `path`. A newer `format` loads with a
    /// warning, oversized files are refused before parsing, and overlong
    /// `name`/`author` strings are cut to the pack limit.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let scheme: Self = pack::parse(path, PackKind::Colors)?;
        scheme.header.warn_if_newer(path, FORMAT);
        Ok(Self {
            header: scheme.header.clamped(),
            colors: scheme.colors,
        })
    }

    /// Writes the colour scheme at `path`, creating its parent directory.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        pack::save(self, path, PackKind::Colors)
    }
}
