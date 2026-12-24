//! The games in the user's Steam libraries, for collections (ROADMAP D58).
//! Steam adds a Start menu entry only when asked to, but it registers every
//! installed game for removal, with its name, folder, and icon file.
//! https://learn.microsoft.com/en-us/windows/win32/msi/uninstall-registry-key

use std::path::PathBuf;

use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::core::{PCWSTR, w};

use crate::render::Icon;
use crate::win32::app_catalog::CATALOG_ICON_SIZE;
use crate::win32::icons::icon_file_image;
use crate::win32::registry::RegKey;

const UNINSTALL_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall");

/// A game Steam registered as installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamGame {
    pub name: String,
    /// The link that starts it through Steam.
    pub link: String,
    pub icon_file: Option<PathBuf>,
    /// The folder it is installed in, when Steam names one.
    pub folder: Option<PathBuf>,
}

impl SteamGame {
    /// The game, unless its folder is gone, and without an icon file that
    /// is. Reads the disk its library is on, which may have to wake up.
    pub fn if_present(mut self) -> Option<Self> {
        if self.folder.as_ref().is_some_and(|folder| !folder.is_dir()) {
            return None;
        }
        self.icon_file = self.icon_file.filter(|file| file.is_file());
        Some(self)
    }

    /// Its icon, at the size `InstalledApp` holds one.
    pub fn icon(&self) -> Option<Icon> {
        icon_file_image(self.icon_file.as_deref()?, CATALOG_ICON_SIZE)
    }
}

/// Every game Steam registered, whether or not the Start menu lists it too.
/// Reads the registry alone, so a menu can wait for it.
pub fn steam_games() -> Vec<SteamGame> {
    let Some(uninstall) = RegKey::open(HKEY_LOCAL_MACHINE, UNINSTALL_KEY) else {
        return Vec::new();
    };
    let read = |key_name: Vec<u16>| {
        let id = steam_id(&String::from_utf16_lossy(&key_name))?;
        let entry = uninstall.child(PCWSTR(key_name.as_ptr()))?;
        Some(SteamGame {
            name: entry.string_value(w!("DisplayName"))?,
            link: format!("steam://rungameid/{id}"),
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
    fn a_game_whose_folder_is_gone_is_not_present() {
        let here = std::env::temp_dir();
        let gone = here.join("plinth-no-such-game");
        let game = |folder: Option<&PathBuf>| SteamGame {
            name: "Alpine".into(),
            link: "steam://rungameid/1".into(),
            icon_file: Some(gone.join("game.ico")),
            folder: folder.cloned(),
        };
        assert_eq!(game(Some(&gone)).if_present(), None);
        let present = game(Some(&here)).if_present().unwrap();
        assert_eq!(present.icon_file, None);
        assert!(game(None).if_present().is_some());
    }

    #[test]
    fn every_listed_game_has_a_name_and_its_own_link() {
        let games = steam_games();
        for (index, game) in games.iter().enumerate() {
            assert!(!game.name.trim().is_empty());
            assert!(games[..index].iter().all(|other| other.link != game.link));
        }
    }
}
