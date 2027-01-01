//! Installed Epic Games Store titles, for collections (ROADMAP F-107, D58).
//!
//! Format source: Epic Games Launcher writes one UTF-8 JSON `.item` manifest
//! per installed product into `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests`
//! (or `<AppDataPath>\Manifests` from `HKLM\SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher`).
//! Each manifest records `DisplayName`, `AppName`, `CatalogNamespace`,
//! `CatalogItemId`, `InstallLocation`, `LaunchExecutable`, `MainGameAppName`,
//! `bIsIncompleteInstall`, `bIsApplication`, and `AppCategories`; Epic's own
//! desktop `.url` shortcuts launch via
//! `com.epicgames.launcher://apps/<CatalogNamespace>%3A<CatalogItemId>%3A<AppName>?action=launch&silent=true`.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::core::{PCWSTR, w};

use crate::ui::ShortcutTarget;
use crate::win32::desktop_items::program_data_directory;
use crate::win32::game_stores::StoreGame;
use crate::win32::registry::RegKey;

const LAUNCHER_KEYS: &[PCWSTR] = &[
    w!(r"SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher"),
    w!(r"SOFTWARE\Epic Games\EpicGamesLauncher"),
];

/// Upper bound on one `.item` manifest file (real manifests are 1-5 KiB).
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
/// Maximum JSON nesting skipped while reading a manifest object.
const MAX_JSON_DEPTH: usize = 16;

/// Every installed Epic Games Store game whose `.item` manifest is present.
pub(crate) fn epic_games() -> Vec<StoreGame> {
    let Some(dir) = manifests_dir() else {
        return Vec::new();
    };
    epic_games_in(&dir)
}

fn manifests_dir() -> Option<PathBuf> {
    for &subkey in LAUNCHER_KEYS {
        if let Some(key) = RegKey::open(HKEY_LOCAL_MACHINE, subkey)
            && let Some(data_path) = key.string_value(w!("AppDataPath"))
        {
            let dir = PathBuf::from(data_path).join("Manifests");
            if dir.is_dir() {
                return Some(dir);
            }
        }
    }
    let fallback = program_data_directory()
        .ok()?
        .join(r"Epic\EpicGamesLauncher\Data\Manifests");
    fallback.is_dir().then_some(fallback)
}

fn epic_games_in(dir: &Path) -> Vec<StoreGame> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
        })
        .collect();
    paths.sort();

    let mut seen = HashSet::new();
    let mut games = Vec::new();
    for path in paths {
        let Some(text) = read_capped_text(&path, MAX_MANIFEST_BYTES) else {
            continue;
        };
        let Some((app_key, game)) = parse_manifest(&text) else {
            continue;
        };
        if seen.insert(app_key) {
            games.push(game);
        }
    }
    games
}

fn read_capped_text(path: &Path, limit: u64) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > limit {
        return None;
    }
    let mut buf = String::new();
    file.take(limit + 1).read_to_string(&mut buf).ok()?;
    (buf.len() as u64 <= limit).then_some(buf)
}

#[derive(Default)]
struct ManifestFields {
    display_name: Option<String>,
    app_name: Option<String>,
    main_game_app_name: Option<String>,
    catalog_namespace: Option<String>,
    catalog_item_id: Option<String>,
    install_location: Option<String>,
    launch_executable: Option<String>,
    incomplete: Option<bool>,
    is_application: Option<bool>,
    categories: Vec<String>,
}

/// Parses one Epic `.item` JSON manifest into `(dedup_key, StoreGame)`.
fn parse_manifest(text: &str) -> Option<(String, StoreGame)> {
    let fields = parse_manifest_fields(text)?;
    if fields.incomplete == Some(true) {
        return None;
    }
    let name = fields.display_name?.trim().to_owned();
    let app_name = fields.app_name?.trim().to_owned();
    if name.is_empty() || app_name.is_empty() {
        return None;
    }
    // Skip DLC, add-ons, and soundtracks that attach to a base game.
    if let Some(main) = fields.main_game_app_name.as_deref().map(str::trim)
        && !main.is_empty()
        && !main.eq_ignore_ascii_case(&app_name)
    {
        return None;
    }
    // Skip Unreal Engine versions, editor plugins, and non-game vault assets.
    if !fields.categories.is_empty() {
        let is_game = fields.categories.iter().any(|cat| {
            let trimmed = cat.trim();
            trimmed.eq_ignore_ascii_case("games")
                || trimmed.len() > 6 && trimmed[..6].eq_ignore_ascii_case("games/")
        });
        if !is_game {
            return None;
        }
    } else if fields.is_application == Some(false) {
        return None;
    }

    let link = epic_launch_url(
        fields.catalog_namespace.as_deref(),
        fields.catalog_item_id.as_deref(),
        &app_name,
    );
    let folder = fields
        .install_location
        .as_deref()
        .map(normalize_windows_path)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let icon_file = fields
        .launch_executable
        .as_deref()
        .map(normalize_windows_path)
        .filter(|exe| !exe.is_empty())
        .and_then(|exe| {
            let exe_path = PathBuf::from(&exe);
            if exe_path.is_absolute() {
                Some(exe_path)
            } else {
                folder.as_ref().map(|dir| dir.join(exe_path))
            }
        });

    let key = app_name.to_ascii_lowercase();
    Some((
        key,
        StoreGame {
            name,
            identity: link.clone(),
            target: ShortcutTarget::Url(link),
            arguments: String::new(),
            working_dir: None,
            icon_file,
            folder,
        },
    ))
}

fn epic_launch_url(namespace: Option<&str>, item_id: Option<&str>, app_name: &str) -> String {
    let ns = namespace.map(str::trim).unwrap_or_default();
    let item = item_id.map(str::trim).unwrap_or_default();
    if !ns.is_empty() && !item.is_empty() {
        format!(
            "com.epicgames.launcher://apps/{ns}%3A{item}%3A{app_name}?action=launch&silent=true"
        )
    } else {
        format!("com.epicgames.launcher://apps/{app_name}?action=launch&silent=true")
    }
}

fn normalize_windows_path(raw: &str) -> String {
    raw.trim().replace('/', "\\")
}

/// Minimal RFC 8259 JSON object reader for flat Epic `.item` manifests.
struct JsonReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonReader<'a> {
    fn new(text: &'a str) -> Self {
        let stripped = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        Self {
            bytes: stripped.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn consume(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn read_string(&mut self) -> Option<String> {
        if !self.consume(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let unit = self.read_hex4()?;
                        if (0xD800..=0xDBFF).contains(&unit) {
                            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                return None;
                            }
                            self.pos += 2;
                            let low = self.read_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return None;
                            }
                            let code = 0x10000
                                + (((u32::from(unit) - 0xD800) << 10) | (u32::from(low) - 0xDC00));
                            out.push(char::from_u32(code)?);
                        } else {
                            out.push(char::from_u32(u32::from(unit))?);
                        }
                    }
                    _ => return None,
                }
                continue;
            }
            if b < 0x20 {
                return None;
            }
            let rest = std::str::from_utf8(&self.bytes[self.pos..]).ok()?;
            let ch = rest.chars().next()?;
            out.push(ch);
            self.pos += ch.len_utf8();
        }
        None
    }

    fn read_hex4(&mut self) -> Option<u16> {
        let slice = self.bytes.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        let text = std::str::from_utf8(slice).ok()?;
        u16::from_str_radix(text, 16).ok()
    }

    fn read_bool(&mut self) -> Option<bool> {
        self.skip_ws();
        if self.bytes[self.pos..].starts_with(b"true") {
            self.pos += 4;
            Some(true)
        } else if self.bytes[self.pos..].starts_with(b"false") {
            self.pos += 5;
            Some(false)
        } else {
            None
        }
    }

    fn read_string_array(&mut self) -> Option<Vec<String>> {
        if !self.consume(b'[') {
            return None;
        }
        let mut items = Vec::new();
        if self.consume(b']') {
            return Some(items);
        }
        loop {
            match self.peek()? {
                b'"' => items.push(self.read_string()?),
                _ => self.skip_value(1)?,
            }
            if self.consume(b',') {
                continue;
            }
            if self.consume(b']') {
                return Some(items);
            }
            return None;
        }
    }

    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth > MAX_JSON_DEPTH {
            return None;
        }
        match self.peek()? {
            b'"' => {
                let _ = self.read_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                if self.consume(b'}') {
                    return Some(());
                }
                loop {
                    let _ = self.read_string()?;
                    if !self.consume(b':') {
                        return None;
                    }
                    self.skip_value(depth + 1)?;
                    if self.consume(b',') {
                        continue;
                    }
                    return self.consume(b'}').then_some(());
                }
            }
            b'[' => {
                self.pos += 1;
                if self.consume(b']') {
                    return Some(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    if self.consume(b',') {
                        continue;
                    }
                    return self.consume(b']').then_some(());
                }
            }
            b't' => self.bytes[self.pos..].starts_with(b"true").then(|| {
                self.pos += 4;
            }),
            b'f' => self.bytes[self.pos..].starts_with(b"false").then(|| {
                self.pos += 5;
            }),
            b'n' => self.bytes[self.pos..].starts_with(b"null").then(|| {
                self.pos += 4;
            }),
            b'-' | b'0'..=b'9' => {
                let start = self.pos;
                while let Some(&b) = self.bytes.get(self.pos) {
                    if b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E') {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                (self.pos > start).then_some(())
            }
            _ => None,
        }
    }
}

fn parse_manifest_fields(text: &str) -> Option<ManifestFields> {
    let mut reader = JsonReader::new(text);
    if !reader.consume(b'{') {
        return None;
    }
    let mut fields = ManifestFields::default();
    if reader.consume(b'}') {
        return Some(fields);
    }
    loop {
        let key = reader.read_string()?;
        if !reader.consume(b':') {
            return None;
        }
        match key.as_str() {
            "DisplayName" if reader.peek() == Some(b'"') => {
                fields.display_name = Some(reader.read_string()?);
            }
            "AppName" if reader.peek() == Some(b'"') => {
                fields.app_name = Some(reader.read_string()?);
            }
            "MainGameAppName" if reader.peek() == Some(b'"') => {
                fields.main_game_app_name = Some(reader.read_string()?);
            }
            "CatalogNamespace" if reader.peek() == Some(b'"') => {
                fields.catalog_namespace = Some(reader.read_string()?);
            }
            "CatalogItemId" if reader.peek() == Some(b'"') => {
                fields.catalog_item_id = Some(reader.read_string()?);
            }
            "InstallLocation" if reader.peek() == Some(b'"') => {
                fields.install_location = Some(reader.read_string()?);
            }
            "LaunchExecutable" if reader.peek() == Some(b'"') => {
                fields.launch_executable = Some(reader.read_string()?);
            }
            "bIsIncompleteInstall" if matches!(reader.peek(), Some(b't' | b'f')) => {
                fields.incomplete = Some(reader.read_bool()?);
            }
            "bIsApplication" if matches!(reader.peek(), Some(b't' | b'f')) => {
                fields.is_application = Some(reader.read_bool()?);
            }
            "AppCategories" if reader.peek() == Some(b'[') => {
                fields.categories = reader.read_string_array()?;
            }
            _ => reader.skip_value(1)?,
        }
        if reader.consume(b',') {
            continue;
        }
        if reader.consume(b'}') {
            return Some(fields);
        }
        return None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_GAME: &str = r#"{
        "FormatVersion": 0,
        "bIsIncompleteInstall": false,
        "LaunchExecutable": "Binaries/Win64/Hades-Win64-Shipping.exe",
        "bIsApplication": true,
        "AppName": "Min",
        "CatalogItemId": "2e52c920c5e64d2fb0c6f331582",
        "CatalogNamespace": "min",
        "DisplayName": "Hades",
        "InstallLocation": "D:\\Epic Games\\Hades",
        "AppCategories": ["public", "games", "applications"],
        "MainGameAppName": "Min",
        "PrereqIds": []
    }"#;

    #[test]
    fn parses_a_valid_epic_game_manifest() {
        let (key, game) = parse_manifest(SAMPLE_GAME).expect("game parsed");
        assert_eq!(key, "min");
        assert_eq!(game.name, "Hades");
        assert_eq!(
            game.identity,
            "com.epicgames.launcher://apps/min%3A2e52c920c5e64d2fb0c6f331582%3AMin?action=launch&silent=true"
        );
        assert_eq!(game.target, ShortcutTarget::Url(game.identity.clone()));
        assert_eq!(game.folder, Some(PathBuf::from(r"D:\Epic Games\Hades")));
        assert_eq!(
            game.icon_file,
            Some(PathBuf::from(
                r"D:\Epic Games\Hades\Binaries\Win64\Hades-Win64-Shipping.exe"
            ))
        );
    }

    #[test]
    fn skips_incomplete_installs_dlc_and_unreal_engine_manifests() {
        let incomplete = SAMPLE_GAME.replace(
            "\"bIsIncompleteInstall\": false",
            "\"bIsIncompleteInstall\": true",
        );
        assert!(parse_manifest(&incomplete).is_none());

        let dlc = SAMPLE_GAME.replace(
            "\"MainGameAppName\": \"Min\"",
            "\"MainGameAppName\": \"Base\"",
        );
        assert!(parse_manifest(&dlc).is_none());

        let engine = r#"{
            "DisplayName": "Unreal Engine 5.4",
            "AppName": "UE_5.4",
            "InstallLocation": "C:\\Program Files\\Epic Games\\UE_5.4",
            "LaunchExecutable": "Engine/Binaries/Win64/UnrealEditor.exe",
            "AppCategories": ["engines", "public"],
            "bIsIncompleteInstall": false
        }"#;
        assert!(parse_manifest(engine).is_none());

        let non_app = r#"{
            "DisplayName": "Soundtrack",
            "AppName": "Ost",
            "bIsApplication": false
        }"#;
        assert!(parse_manifest(non_app).is_none());
    }

    #[test]
    fn handles_unicode_escapes_bom_and_hostile_nesting() {
        let utf8_bom = "\u{FEFF}{\"DisplayName\":\"Pok\\u00e9mon \\uD83D\\uDE80\",\"AppName\":\"Rocket\",\"AppCategories\":[\"games/action\"],\"Nested\":{\"a\":[1,true,null,-2.5]}}";
        let (_, game) = parse_manifest(utf8_bom).expect("parsed with BOM and escapes");
        assert_eq!(game.name, "Pokémon \u{1F680}");
        assert_eq!(
            game.identity,
            "com.epicgames.launcher://apps/Rocket?action=launch&silent=true"
        );

        let deeply_nested = format!("{{\"Extra\":{}0{}}}", "[".repeat(40), "]".repeat(40));
        assert!(parse_manifest(&deeply_nested).is_none());
    }

    #[test]
    fn reads_only_item_manifests_and_deduplicates_by_app_name() {
        let dir = std::env::temp_dir().join(format!("plinth-epic-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.item"), SAMPLE_GAME).unwrap();
        std::fs::write(dir.join("b.item"), SAMPLE_GAME).unwrap();
        std::fs::write(dir.join("ignore.json"), SAMPLE_GAME).unwrap();
        std::fs::write(dir.join("broken.item"), "{not json").unwrap();

        let games = epic_games_in(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].name, "Hades");
    }
}
