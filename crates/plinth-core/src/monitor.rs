//! Pure display-monitor descriptors and stable monitor identifiers
//! (ROADMAP F-19, D38).
//!
//! No Windows calls live here: `plinth-platform` reads `QueryDisplayConfig`
//! target/EDID IDs (falling back to `MONITORINFOEXW` device name and geometry)
//! and passes [`MonitorInfo`] values into `plinth-core`.

use serde::{Deserialize, Serialize};

use crate::geometry::Rect;

/// Maximum length of a persisted monitor identifier in characters.
pub const MAX_MONITOR_ID_CHARS: usize = 128;

/// A stable identifier for a physical monitor across reconnects and sleep/wake
/// cycles (ROADMAP F-19, D38).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MonitorId(pub String);

impl MonitorId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }

    /// Trims and caps an untrusted monitor id, returning `None` when empty.
    pub fn clamped(self) -> Option<Self> {
        let trimmed: String = self.0.trim().chars().take(MAX_MONITOR_ID_CHARS).collect();
        (!trimmed.is_empty()).then_some(Self(trimmed))
    }
}

/// Snapshot of a connected display's identity, geometry, and scaling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    pub id: MonitorId,
    /// Friendly display name (for example `"DELL U2720Q"`), possibly empty.
    pub name: String,
    /// Win32 GDI device name (for example `\\.\DISPLAY1`).
    pub device_name: String,
    /// Full display bounds in virtual-desktop physical pixels.
    pub rect: Rect,
    /// Usable work area (excluding taskbar and docked bars) in physical pixels.
    pub work: Rect,
    /// Effective monitor DPI (`96` is 100 %).
    pub dpi: u32,
    pub primary: bool,
}

impl MonitorInfo {
    /// Monitor DPI clamped to at least 96 (100 %).
    pub fn effective_dpi(&self) -> u32 {
        self.dpi.max(96)
    }

    /// Short human-readable label for menus, Settings, and debug tables.
    pub fn display_label(&self, index: usize) -> String {
        let suffix = if self.primary { " (Primary)" } else { "" };
        let name = self.name.trim();
        if name.is_empty() {
            format!("Display {}{suffix}", index + 1)
        } else {
            format!("{}. {name}{suffix}", index + 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_id_clamps_whitespace_and_length() {
        assert_eq!(MonitorId::new("  ").clamped(), None);
        assert_eq!(
            MonitorId::new(" edid:1234:5678 ").clamped(),
            Some(MonitorId::new("edid:1234:5678"))
        );
        let long = "x".repeat(MAX_MONITOR_ID_CHARS + 20);
        let clamped = MonitorId::new(long).clamped().unwrap();
        assert_eq!(clamped.as_str().len(), MAX_MONITOR_ID_CHARS);
        assert!(!clamped.is_empty());
    }

    #[test]
    fn display_label_uses_friendly_name_and_primary_suffix() {
        let named = MonitorInfo {
            id: MonitorId::new("m1"),
            name: "DELL U2720Q".into(),
            device_name: r"\\.\DISPLAY1".into(),
            rect: Rect::new(0, 0, 2560, 1440),
            work: Rect::new(0, 0, 2560, 1400),
            dpi: 144,
            primary: true,
        };
        assert_eq!(named.display_label(0), "1. DELL U2720Q (Primary)");
        assert_eq!(named.effective_dpi(), 144);

        let unnamed = MonitorInfo {
            id: MonitorId::new("m2"),
            name: "  ".into(),
            device_name: r"\\.\DISPLAY2".into(),
            rect: Rect::new(2560, 0, 1920, 1080),
            work: Rect::new(2560, 0, 1920, 1040),
            dpi: 0,
            primary: false,
        };
        assert_eq!(unnamed.display_label(1), "Display 2");
        assert_eq!(unnamed.effective_dpi(), 96);
    }
}
