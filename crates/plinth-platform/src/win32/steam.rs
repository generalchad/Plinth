//! The games in the user's Steam libraries, for collections (ROADMAP D58).
//! Steam adds a Start menu entry only when asked to, but it registers every
//! installed game for removal, with its name, folder, and icon file.
//! https://learn.microsoft.com/en-us/windows/win32/msi/uninstall-registry-key

use std::path::PathBuf;

use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::core::{PCWSTR, w};

use crate::ui::ShortcutTarget;
use crate::win32::game_stores::StoreGame;
use crate::win32::registry::RegKey;

const UNINSTALL_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall");

/// Every game Steam registered, whether or not the Start menu lists it too.
/// Reads the registry alone.
pub(crate) fn steam_games() -> Vec<StoreGame> {
    let Some(uninstall) = RegKey::open(HKEY_LOCAL_MACHINE, UNINSTALL_KEY) else {
        return Vec::new();
    };
    let read = |key_name: Vec<u16>| {
        let id = steam_id(&String::from_utf16_lossy(&key_name))?;
        let entry = uninstall.child(PCWSTR(key_name.as_ptr()))?;
        let link = format!("steam://rungameid/{id}");
        Some(StoreGame {
            name: entry.string_value(w!("DisplayName"))?,
            identity: link.clone(),
            target: ShortcutTarget::Url(link),
            arguments: String::new(),
            working_dir: None,
            icon_file: entry.string_value(w!("DisplayIcon")).map(PathBuf::from),
            folder: entry.string_value(w!("InstallLocation")).map(PathBuf::from),
        })
    };
    uninstall.subkeys().into_iter().filter_map(read).collect()
}

/// The game's id in the name of its removal entry, `Steam App <id>`.
fn steam_id(key_name: &str) -> Option<u32> {
    let id = key_name.trim_end_matches('\0').strip_prefix("Steam App ")?;
    id.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_steam_removal_entry_names_a_game() {
        assert_eq!(steam_id("Steam App 400\0"), Some(400));
        assert_eq!(steam_id("Steam App 400"), Some(400));
        assert_eq!(steam_id("Steam"), None);
        assert_eq!(steam_id("Steam App "), None);
        assert_eq!(steam_id("Steam App 4&x"), None);
    }

    #[test]
    fn every_listed_game_has_a_name_and_its_own_link() {
        let games = steam_games();
        for (index, game) in games.iter().enumerate() {
            assert!(!game.name.trim().is_empty());
            assert!(
                games[..index]
                    .iter()
                    .all(|other| other.identity != game.identity)
            );
        }
    }
}
