//! Installed GOG and GOG Galaxy titles, for collections (ROADMAP F-107, D58).
//!
//! Format source: GOG standalone installers and GOG Galaxy register each
//! installed title under `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<GameID>`
//! (and `HKLM\SOFTWARE\GOG.com\Games\<GameID>` on 32-bit views), with string
//! values `gameName`, `dependsOn` (non-empty for DLC/expansions), `path`,
//! `exe`, `exeFile`, `launchParam`, `workingDir`, and `icon`. GOG installers
//! also place `goggame-<GameID>.ico` inside `path`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::core::{PCWSTR, w};

use crate::ui::ShortcutTarget;
use crate::win32::game_stores::StoreGame;
use crate::win32::registry::RegKey;

const GAMES_KEYS: &[PCWSTR] = &[
    w!(r"SOFTWARE\WOW6432Node\GOG.com\Games"),
    w!(r"SOFTWARE\GOG.com\Games"),
];

const GALAXY_PATHS_KEYS: &[PCWSTR] = &[
    w!(r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient\paths"),
    w!(r"SOFTWARE\GOG.com\GalaxyClient\paths"),
];

/// Every game GOG registered in HKLM. Reads the registry alone.
pub(crate) fn gog_games() -> Vec<StoreGame> {
    let galaxy = galaxy_client_exe();
    let mut seen = HashSet::new();
    let mut games = Vec::new();
    for &subkey in GAMES_KEYS {
        let Some(root) = RegKey::open(HKEY_LOCAL_MACHINE, subkey) else {
            continue;
        };
        for key_name in root.subkeys() {
            let Some(id) = gog_game_id(&String::from_utf16_lossy(&key_name)) else {
                continue;
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some(entry) = root.child(PCWSTR(key_name.as_ptr())) else {
                continue;
            };
            let raw = GogRegistryEntry {
                id,
                name: entry.string_value(w!("gameName")),
                depends_on: entry.string_value(w!("dependsOn")),
                path: entry.string_value(w!("path")),
                exe: entry.string_value(w!("exe")),
                exe_file: entry.string_value(w!("exeFile")),
                launch_param: entry.string_value(w!("launchParam")),
                working_dir: entry.string_value(w!("workingDir")),
                icon: entry.string_value(w!("icon")),
            };
            if let Some(game) = build_gog_game(raw, galaxy.as_deref()) {
                games.push(game);
            }
        }
    }
    games
}

fn galaxy_client_exe() -> Option<PathBuf> {
    for &subkey in GALAXY_PATHS_KEYS {
        if let Some(key) = RegKey::open(HKEY_LOCAL_MACHINE, subkey)
            && let Some(dir) = key.string_value(w!("client"))
        {
            return Some(PathBuf::from(dir).join("GalaxyClient.exe"));
        }
    }
    None
}

/// A GOG product key name is its numeric game ID (for example `1207664643`).
fn gog_game_id(key_name: &str) -> Option<String> {
    let id = key_name.trim_end_matches('\0').trim();
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_owned())
}

#[derive(Default)]
struct GogRegistryEntry {
    id: String,
    name: Option<String>,
    depends_on: Option<String>,
    path: Option<String>,
    exe: Option<String>,
    exe_file: Option<String>,
    launch_param: Option<String>,
    working_dir: Option<String>,
    icon: Option<String>,
}

fn build_gog_game(entry: GogRegistryEntry, galaxy_client: Option<&Path>) -> Option<StoreGame> {
    if entry
        .depends_on
        .as_deref()
        .is_some_and(|dep| !dep.trim().is_empty())
    {
        return None;
    }
    let name = entry.name?.trim().to_owned();
    if name.is_empty() {
        return None;
    }
    let folder = entry
        .path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let resolved_exe = resolve_exe(
        entry.exe.as_deref(),
        entry.exe_file.as_deref(),
        folder.as_deref(),
    );

    let (target, arguments, working_dir) = if let Some(exe) = resolved_exe {
        let args = entry
            .launch_param
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        let work = entry
            .working_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from);
        (ShortcutTarget::Path(exe), args, work)
    } else if let (Some(client), Some(dir)) = (galaxy_client, folder.as_deref()) {
        let args = format!(
            "/command=runGame /gameId={} /path=\"{}\"",
            entry.id,
            dir.display()
        );
        let work = client.parent().map(Path::to_path_buf);
        (ShortcutTarget::Path(client.to_path_buf()), args, work)
    } else {
        return None;
    };

    let icon_file = entry
        .icon
        .as_deref()
        .map(str::trim)
        .filter(|icon| !icon.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            folder
                .as_ref()
                .map(|dir| dir.join(format!("goggame-{}.ico", entry.id)))
        });

    Some(StoreGame {
        name,
        identity: format!("goggalaxy://rungame/{}", entry.id),
        target,
        arguments,
        working_dir,
        icon_file,
        folder,
    })
}

fn resolve_exe(
    exe: Option<&str>,
    exe_file: Option<&str>,
    folder: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(exe) = exe.map(str::trim).filter(|exe| !exe.is_empty()) {
        let path = PathBuf::from(exe);
        return if path.is_absolute() {
            Some(path)
        } else {
            folder.map(|dir| dir.join(path))
        };
    }
    let file = exe_file.map(str::trim).filter(|file| !file.is_empty())?;
    folder.map(|dir| dir.join(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numeric_subkeys_identify_gog_games() {
        assert_eq!(gog_game_id("1207664643\0"), Some("1207664643".into()));
        assert_eq!(gog_game_id("42"), Some("42".into()));
        assert_eq!(gog_game_id(""), None);
        assert_eq!(gog_game_id("GalaxyClient"), None);
        assert_eq!(gog_game_id("1207a"), None);
    }

    #[test]
    fn builds_a_direct_shortcut_with_arguments_working_dir_and_gog_icon() {
        let entry = GogRegistryEntry {
            id: "1207664643".into(),
            name: Some("The Witcher 3: Wild Hunt".into()),
            depends_on: Some(String::new()),
            path: Some(r"D:\GOG Games\Witcher 3".into()),
            exe: Some(r"D:\GOG Games\Witcher 3\bin\x64\witcher3.exe".into()),
            exe_file: Some("witcher3.exe".into()),
            launch_param: Some("-skipintro".into()),
            working_dir: Some(r"D:\GOG Games\Witcher 3\bin\x64".into()),
            icon: None,
        };
        let game = build_gog_game(entry, None).expect("game built");
        assert_eq!(game.name, "The Witcher 3: Wild Hunt");
        assert_eq!(game.identity, "goggalaxy://rungame/1207664643");
        assert_eq!(
            game.target,
            ShortcutTarget::Path(PathBuf::from(
                r"D:\GOG Games\Witcher 3\bin\x64\witcher3.exe"
            ))
        );
        assert_eq!(game.arguments, "-skipintro");
        assert_eq!(
            game.working_dir,
            Some(PathBuf::from(r"D:\GOG Games\Witcher 3\bin\x64"))
        );
        assert_eq!(
            game.icon_file,
            Some(PathBuf::from(
                r"D:\GOG Games\Witcher 3\goggame-1207664643.ico"
            ))
        );
    }

    #[test]
    fn skips_dlc_entries_with_depends_on_and_falls_back_to_exe_file_or_galaxy() {
        let dlc = GogRegistryEntry {
            id: "1207664644".into(),
            name: Some("Blood and Wine".into()),
            depends_on: Some("1207664643".into()),
            path: Some(r"D:\GOG Games\Witcher 3".into()),
            exe: Some(r"D:\GOG Games\Witcher 3\bin\x64\witcher3.exe".into()),
            ..Default::default()
        };
        assert!(build_gog_game(dlc, None).is_none());

        let relative = GogRegistryEntry {
            id: "99".into(),
            name: Some("Classic".into()),
            path: Some(r"C:\GOG Games\Classic".into()),
            exe_file: Some("classic.exe".into()),
            ..Default::default()
        };
        let built = build_gog_game(relative, None).expect("exeFile fallback");
        assert_eq!(
            built.target,
            ShortcutTarget::Path(PathBuf::from(r"C:\GOG Games\Classic\classic.exe"))
        );

        let galaxy_only = GogRegistryEntry {
            id: "777".into(),
            name: Some("Galaxy Title".into()),
            path: Some(r"D:\GOG Games\Galaxy Title".into()),
            ..Default::default()
        };
        let client = Path::new(r"C:\Program Files (x86)\GOG Galaxy\GalaxyClient.exe");
        let via_galaxy = build_gog_game(galaxy_only, Some(client)).expect("Galaxy fallback");
        assert_eq!(
            via_galaxy.target,
            ShortcutTarget::Path(client.to_path_buf())
        );
        assert_eq!(
            via_galaxy.arguments,
            r#"/command=runGame /gameId=777 /path="D:\GOG Games\Galaxy Title""#
        );
        assert_eq!(
            via_galaxy.working_dir,
            Some(PathBuf::from(r"C:\Program Files (x86)\GOG Galaxy"))
        );
    }
}
