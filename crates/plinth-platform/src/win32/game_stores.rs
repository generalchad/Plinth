//! Installed games discovered from PC game stores (Steam, Epic Games Store,
//! and GOG) for Collections (ROADMAP F-107, D58). Stores often skip Start menu
//! shortcuts, so Plinth reads their local installation records directly.

use std::path::PathBuf;

use crate::render::Icon;
use crate::ui::ShortcutTarget;
use crate::win32::app_catalog::CATALOG_ICON_SIZE;
use crate::win32::icons::icon_file_image;
use crate::win32::{epic, gog, steam};

/// A game a PC store registered as installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreGame {
    pub name: String,
    /// Store identity URL used by `plinth_core::collections` to classify the
    /// game and deduplicate it against Start menu entries (for example
    /// `steam://rungameid/400`, `com.epicgames.launcher://apps/...`, or
    /// `goggalaxy://rungame/1207664643`).
    pub identity: String,
    /// What the created shortcut launches: a store protocol URL or a program.
    pub target: ShortcutTarget,
    /// Optional command-line arguments for a program target.
    pub arguments: String,
    /// Optional working directory for a program target.
    pub working_dir: Option<PathBuf>,
    /// The `.ico` or `.exe` file its icon comes from.
    pub icon_file: Option<PathBuf>,
    /// The install folder, when the store names one.
    pub folder: Option<PathBuf>,
}

impl StoreGame {
    /// The game, unless its install folder or executable is gone, and with
    /// missing icon/working-directory paths dropped. Reads the disk the
    /// library is on, which may have to wake up.
    pub fn if_present(mut self) -> Option<Self> {
        if self.folder.as_ref().is_some_and(|folder| !folder.is_dir()) {
            return None;
        }
        if let ShortcutTarget::Path(path) = &self.target
            && !path.is_file()
        {
            return None;
        }
        self.working_dir = self.working_dir.filter(|dir| dir.is_dir());
        self.icon_file = self.icon_file.filter(|file| file.is_file());
        if self.icon_file.is_none()
            && let ShortcutTarget::Path(path) = &self.target
        {
            self.icon_file = Some(path.clone());
        }
        Some(self)
    }

    /// Its icon, at the size `InstalledApp` holds one.
    pub fn icon(&self) -> Option<Icon> {
        icon_file_image(self.icon_file.as_deref()?, CATALOG_ICON_SIZE)
    }
}

/// Every game Steam, Epic Games Store, and GOG registered on this machine,
/// whether or not the Start menu lists it too.
pub fn store_games() -> Vec<StoreGame> {
    let mut games = steam::steam_games();
    games.extend(epic::epic_games());
    games.extend(gog::gog_games());
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_whose_folder_or_executable_is_gone_is_not_present() {
        let here = std::env::temp_dir();
        let gone = here.join("plinth-no-such-store-game");
        let exe = here.join(format!("plinth-store-game-{}.exe", std::process::id()));
        std::fs::write(&exe, b"stub").unwrap();

        let url_game = |folder: Option<&PathBuf>| StoreGame {
            name: "Alpine".into(),
            identity: "steam://rungameid/1".into(),
            target: ShortcutTarget::Url("steam://rungameid/1".into()),
            arguments: String::new(),
            working_dir: None,
            icon_file: Some(gone.join("game.ico")),
            folder: folder.cloned(),
        };
        assert_eq!(url_game(Some(&gone)).if_present(), None);
        let present = url_game(Some(&here)).if_present().unwrap();
        assert_eq!(present.icon_file, None);
        assert!(url_game(None).if_present().is_some());

        let missing_exe = StoreGame {
            name: "Gone".into(),
            identity: "goggalaxy://rungame/1".into(),
            target: ShortcutTarget::Path(gone.join("game.exe")),
            arguments: String::new(),
            working_dir: Some(gone.clone()),
            icon_file: None,
            folder: Some(here.clone()),
        };
        assert_eq!(missing_exe.if_present(), None);

        let present_exe = StoreGame {
            name: "Present".into(),
            identity: "goggalaxy://rungame/2".into(),
            target: ShortcutTarget::Path(exe.clone()),
            arguments: "-windowed".into(),
            working_dir: Some(gone.clone()),
            icon_file: Some(gone.join("goggame-2.ico")),
            folder: Some(here.clone()),
        }
        .if_present()
        .unwrap();
        assert_eq!(present_exe.working_dir, None);
        assert_eq!(present_exe.icon_file, Some(exe.clone()));

        let _ = std::fs::remove_file(&exe);
    }

    #[test]
    fn every_listed_store_game_has_a_name_and_unique_identity() {
        let games = store_games();
        for (index, game) in games.iter().enumerate() {
            assert!(!game.name.trim().is_empty());
            assert!(
                games[..index]
                    .iter()
                    .all(|other| !other.identity.eq_ignore_ascii_case(&game.identity))
            );
        }
    }
}
