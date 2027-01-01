//! Reading workplace policy values from Windows' standard Group Policy keys
//! (`HKLM\SOFTWARE\Policies\Plinth` over `HKCU\SOFTWARE\Policies\Plinth`;
//! ROADMAP F-83, D48).
//!
//! Only raw registry values are read here; `plinth-config::Policy` parses,
//! merges (`HKLM` over `HKCU`), and overlays them over `WindowSettings`.

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::core::{PCWSTR, w};

use crate::win32::registry::RegKey;
use crate::win32::system::wide;

/// Registry subkey holding Plinth workplace policies under `HKLM` and `HKCU`.
pub const POLICY_SUBKEY: &str = r"SOFTWARE\Policies\Plinth";

const POLICY_SUBKEY_W: PCWSTR = w!(r"SOFTWARE\Policies\Plinth");

/// One raw registry value read from `SOFTWARE\Policies\Plinth`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryValue {
    Dword(u32),
    Text(String),
}

/// Raw policy entries read from the machine (`HKLM`) and user (`HKCU`) hives.
/// `HKLM` wins over `HKCU` when merged by `plinth-config::Policy`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyLayers {
    pub machine: Vec<(String, RegistryValue)>,
    pub user: Vec<(String, RegistryValue)>,
}

/// Reads all supported (`REG_DWORD`, `REG_SZ`, `REG_EXPAND_SZ`) values from
/// `HKLM\SOFTWARE\Policies\Plinth` and `HKCU\SOFTWARE\Policies\Plinth`.
/// Missing or unreadable keys yield empty lists rather than errors.
pub fn read_policy_layers() -> PolicyLayers {
    PolicyLayers {
        machine: read_hive(HKEY_LOCAL_MACHINE),
        user: read_hive(HKEY_CURRENT_USER),
    }
}

fn read_hive(hive: HKEY) -> Vec<(String, RegistryValue)> {
    let Some(key) = RegKey::open(hive, POLICY_SUBKEY_W) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for name in key.value_names() {
        let name_w = wide(&name);
        let value = if let Some(raw) = key.dword_value(PCWSTR(name_w.as_ptr())) {
            RegistryValue::Dword(raw)
        } else if let Some(text) = key.raw_string_value(PCWSTR(name_w.as_ptr())) {
            RegistryValue::Text(text)
        } else {
            tracing::debug!(name, "ignoring unsupported policy registry value type");
            continue;
        };
        entries.push((name, value));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_subkey_matches_wide_constant() {
        // SAFETY: `POLICY_SUBKEY_W` is a static NUL-terminated UTF-16 literal.
        let decoded = unsafe { POLICY_SUBKEY_W.to_string().unwrap() };
        assert_eq!(decoded, POLICY_SUBKEY);
    }

    #[test]
    fn reading_policy_layers_succeeds_read_only() {
        let _layers = read_policy_layers();
    }
}
