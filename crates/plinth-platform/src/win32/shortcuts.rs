//! Creating shortcuts: `.lnk` files from shell items, for drags that carry a
//! shell ID list instead of files (a Start-menu tile or a taskbar app, ROADMAP
//! F-50), for files and folders dropped on a normal space, which holds
//! shortcuts (D3), and for apps picked from the Applications folder (F-53),
//! and `.lnk` or `.url` files from a target typed in the "Custom shortcut"
//! dialog.
//!
//! Explorer's behavior when a shell item is dropped on a folder is to write a
//! shortcut beside the folder's contents. The shortcut points at the item's
//! shell ID list rather than a path, so a packaged app with no filesystem path
//! gets a working `.lnk` too.

use std::path::{Path, PathBuf};

use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    ILGetSize, IShellItem, IShellLinkW, SHCreateItemFromParsingName, SHGetIDListFromObject, SIGDN,
    SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY, ShellLink,
};
use windows::core::{Interface, PCWSTR};

use crate::error::PlatformError;
use crate::input::ShellItem;
use crate::ui::{CustomShortcut, ShortcutTarget};
use crate::win32::system::wide;

/// Writes a `.lnk` at `path` that opens `item` when used, the way Explorer
/// creates a shortcut for a Start-menu or taskbar item. The link's target is
/// the item's shell ID list, so a packaged app with no file path works the
/// same as a plain one. `path`'s parent folder must already exist, and OLE
/// must be initialized on this thread (the runtime does both).
pub fn create_shortcut(item: &ShellItem, path: &Path) -> Result<(), PlatformError> {
    // SAFETY: OLE is initialized on this thread; the item's ID list bytes
    // outlive the call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetIDList(item.id_list.as_ptr().cast::<ITEMIDLIST>())?;
        save_link(&link, path)
    }
}

/// Writes the shortcut `shortcut` describes at `path`: a `.lnk` to a path
/// (with its arguments, starting in the target's folder), or a `.url`
/// Internet shortcut to a URL. The caller picks `path`'s extension from
/// `ShortcutTarget::extension`.
pub fn create_custom_shortcut(shortcut: &CustomShortcut, path: &Path) -> Result<(), PlatformError> {
    let icon_file = shortcut.icon_file.as_deref();
    match &shortcut.target {
        ShortcutTarget::Path(target) => create_path_shortcut(
            target,
            &shortcut.arguments,
            shortcut.working_dir.as_deref(),
            icon_file,
            path,
        ),
        ShortcutTarget::Url(url) => {
            let text = internet_shortcut(url, icon_file);
            std::fs::write(path, profile_bytes(&text)).map_err(PlatformError::from)
        }
    }
}

fn create_path_shortcut(
    target: &Path,
    arguments: &str,
    working_dir: Option<&Path>,
    icon_file: Option<&Path>,
    path: &Path,
) -> Result<(), PlatformError> {
    let target_text = wide(&target.to_string_lossy());
    let arguments = wide(arguments.trim());
    let folder = working_dir
        .filter(|dir| dir.is_dir())
        .or_else(|| target.parent().filter(|_| target.is_file()))
        .map(|folder| wide(&folder.to_string_lossy()));
    let icon_file = icon_file.map(|file| wide(&file.to_string_lossy()));
    // SAFETY: OLE is initialized on this thread; every string is
    // NUL-terminated and outlives the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(target_text.as_ptr()))?;
        link.SetArguments(PCWSTR(arguments.as_ptr()))?;
        if let Some(folder) = &folder {
            link.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
        }
        if let Some(icon_file) = &icon_file {
            link.SetIconLocation(PCWSTR(icon_file.as_ptr()), 0)?;
        }
        save_link(&link, path)
    }
}

/// Saves a configured shell link to `path`.
unsafe fn save_link(link: &IShellLinkW, path: &Path) -> Result<(), PlatformError> {
    let file = wide(&path.to_string_lossy().replace('/', "\\"));
    // SAFETY: `link` is live and `file` outlives the call.
    unsafe {
        let persist: IPersistFile = link.cast()?;
        persist.Save(PCWSTR(file.as_ptr()), true)?;
    }
    Ok(())
}

/// The text of a `.url` Internet shortcut: the `[InternetShortcut]` section
/// with its `URL` key, which is all Explorer needs to open it, and the file
/// its icon comes from.
fn internet_shortcut(url: &str, icon_file: Option<&Path>) -> String {
    let mut text = format!("[InternetShortcut]\r\nURL={url}\r\n");
    if let Some(file) = icon_file {
        text.push_str(&format!("IconFile={}\r\nIconIndex=0\r\n", file.display()));
    }
    text
}

/// The bytes of a profile (INI) file. Windows reads one in the system code
/// page unless it starts with a UTF-16 byte order mark.
fn profile_bytes(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    std::iter::once(0xFEFF)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Turns a typed path into an existing file or folder, the way the Run
/// dialog reads it: `%VARIABLES%` are expanded, and a bare program name
/// (`notepad`) is looked up on the search path with `.exe` assumed. `None`
/// when nothing exists there.
pub fn resolve_path(typed: &Path) -> Option<PathBuf> {
    let expanded = expand_environment(&typed.to_string_lossy());
    let path = PathBuf::from(&expanded);
    if path.exists() {
        return Some(path);
    }
    if path.components().count() == 1 {
        return search_path(&expanded);
    }
    None
}

/// Expands `%NAME%` environment variables.
/// https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-expandenvironmentstringsw
fn expand_environment(text: &str) -> String {
    let source = wide(text);
    let mut buffer = vec![0u16; 1024];
    // SAFETY: `source` is NUL-terminated; the buffer length bounds the write.
    let written = unsafe { ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut buffer)) };
    if written == 0 || written as usize > buffer.len() {
        return text.to_string();
    }
    String::from_utf16_lossy(&buffer[..written as usize - 1])
}

/// Finds a program by name on the search path, assuming `.exe`.
/// https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-searchpathw
fn search_path(name: &str) -> Option<PathBuf> {
    let name = wide(name);
    let extension = wide(".exe");
    let mut buffer = vec![0u16; 1024];
    // SAFETY: both strings are NUL-terminated; the buffer length bounds the
    // write.
    let length = unsafe {
        SearchPathW(
            PCWSTR::null(),
            PCWSTR(name.as_ptr()),
            PCWSTR(extension.as_ptr()),
            Some(&mut buffer),
            None,
        )
    } as usize;
    (length > 0 && length < buffer.len())
        .then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

/// The shell item for the file or folder at `path`, as a drag of it would
/// carry it: Explorer's display name, so a shortcut made from it is named as
/// one made by an Alt-drag is, and its ID list. `None` when the shell cannot
/// parse the path (it is gone). OLE must be initialized on this thread.
pub fn shell_item_at(path: &Path) -> Option<ShellItem> {
    let path = wide(&path.to_string_lossy().replace('/', "\\"));
    // SAFETY: OLE is initialized on this thread; `path` is NUL-terminated and
    // outlives the call.
    let item: IShellItem =
        unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None) }.ok()?;
    shell_item(&item)
}

/// One `ShellItem` from a live shell item, or `None` when its ID list cannot be
/// read.
pub(crate) fn shell_item(item: &IShellItem) -> Option<ShellItem> {
    // SAFETY: the ID list is copied before it is freed with the shell
    // allocator the API documents.
    let id_list = unsafe {
        let pidl = SHGetIDListFromObject(item).ok()?;
        let size = ILGetSize(Some(pidl)) as usize;
        let id_list = std::slice::from_raw_parts(pidl.cast::<u8>(), size).to_vec();
        CoTaskMemFree(Some(pidl.cast::<core::ffi::c_void>()));
        id_list
    };
    Some(ShellItem {
        name: display_name(item, SIGDN_NORMALDISPLAY).unwrap_or_default(),
        path: display_name(item, SIGDN_FILESYSPATH).map(PathBuf::from),
        id_list,
    })
}

/// A shell item's name in the `form` asked for, or `None` when the shell
/// cannot give one (`SIGDN_FILESYSPATH` fails for a virtual item).
pub(crate) fn display_name(item: &IShellItem, form: SIGDN) -> Option<String> {
    // SAFETY: the returned string is copied before it is freed with the shell
    // allocator the API documents.
    unsafe {
        let name = item.GetDisplayName(form).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
        text
    }
}

/// Reads the stored path without resolving a missing link or opening its target.
/// COM must be initialized on the calling thread.
pub fn link_target(link_path: &Path) -> Option<PathBuf> {
    use windows::Win32::System::Com::STGM_READ;
    use windows::Win32::UI::Shell::SLGP_RAWPATH;

    let file = wide(&link_path.to_string_lossy());
    let mut read = [0u16; 520];
    // SAFETY: the caller initialized COM, file is NUL-terminated and lives
    // through Load, and read is the writable buffer passed to GetPath.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        persist.Load(PCWSTR(file.as_ptr()), STGM_READ).ok()?;
        link.GetPath(&mut read, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
    }
    let length = read.iter().position(|unit| *unit == 0)?;
    (length > 0).then(|| PathBuf::from(String::from_utf16_lossy(&read[..length])))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app writes a shortcut under a temporary name and renames it, so
    /// the link must not depend on the name it was saved under.
    #[test]
    fn a_link_saved_under_another_name_still_points_at_its_target() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

        let folder =
            std::env::temp_dir().join(format!("plinth-shortcut-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let target = folder.join("target.txt");
        std::fs::write(&target, "x").unwrap();
        let (temp, link_path) = (folder.join("~written.tmp"), folder.join("Target.lnk"));
        // SAFETY: this test thread enters its own apartment for the shell
        // link object, and leaves it to the thread's end.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

        let shortcut = CustomShortcut {
            target: ShortcutTarget::Path(target.clone()),
            arguments: String::new(),
            name: "Target".to_owned(),
            working_dir: None,
            icon_file: None,
        };
        create_custom_shortcut(&shortcut, &temp).unwrap();
        std::fs::rename(&temp, &link_path).unwrap();

        let read = link_target(&link_path).unwrap();
        // The temp folder can be spelled with a short name; the link's is long.
        let same_file = std::fs::canonicalize(&read).ok() == std::fs::canonicalize(&target).ok();
        let _ = std::fs::remove_dir_all(&folder);
        assert!(same_file, "the link points at {}", read.display());
    }

    /// A file dropped on a normal space gets a shortcut made from its shell
    /// item, named and linked as an Alt-drag of it would be.
    #[test]
    fn a_shortcut_made_from_a_path_points_at_that_file() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

        let folder =
            std::env::temp_dir().join(format!("plinth-shell-item-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let target = folder.join("notes.txt");
        std::fs::write(&target, "x").unwrap();
        let link_path = folder.join("Notes.lnk");
        // SAFETY: this test thread enters its own apartment for the shell
        // objects, and leaves it to the thread's end.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

        let item = shell_item_at(&target).expect("the shell reads a real file");
        create_shortcut(&item, &link_path).unwrap();
        let read = link_target(&link_path).unwrap();
        let gone = shell_item_at(&folder.join("missing.txt"));
        let same =
            |a: &Path, b: &Path| std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok();
        let (named, at_path, points) = (
            item.name.starts_with("notes"),
            item.path.as_deref().is_some_and(|path| same(path, &target)),
            same(&read, &target),
        );
        let _ = std::fs::remove_dir_all(&folder);
        assert!(named, "named {}", item.name);
        assert!(at_path && !item.id_list.is_empty());
        assert!(points, "the link points at {}", read.display());
        assert!(gone.is_none());
    }

    #[test]
    fn an_internet_shortcut_names_its_url() {
        assert_eq!(
            internet_shortcut("https://example.com", None),
            "[InternetShortcut]\r\nURL=https://example.com\r\n"
        );
        assert_eq!(
            internet_shortcut("steam://rungameid/1", Some(Path::new(r"C:\Icons\a.ico"))),
            "[InternetShortcut]\r\nURL=steam://rungameid/1\r\n\
             IconFile=C:\\Icons\\a.ico\r\nIconIndex=0\r\n"
        );
    }

    /// The shell, not this file, decides whether the shortcut's icon file is
    /// found, also when its path is outside the system code page.
    #[test]
    fn a_shortcut_shows_the_icon_file_it_names() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

        use crate::win32::icons::IconCache;

        let folder =
            std::env::temp_dir().join(format!("plinth-icon-file-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        // SAFETY: this test thread enters its own apartment for the shell
        // objects, and leaves it to the thread's end.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut centers = Vec::new();
        for name in ["plain", "\u{0416}\u{6F22}"] {
            let icon_file = folder.join(name).with_extension("ico");
            std::fs::write(&icon_file, magenta_icon()).unwrap();
            let read = crate::win32::icons::icon_file_image(&icon_file, 48).expect("an image");
            assert_eq!((read.width(), read.height()), (48, 48));
            assert_eq!(read.pixels()[..4], [255, 0, 255, 255]);
            for target in [
                ShortcutTarget::Url("steam://rungameid/1".to_owned()),
                ShortcutTarget::Path(folder.clone()),
            ] {
                let path = folder.join(name).with_extension(target.extension());
                let shortcut = CustomShortcut {
                    target,
                    arguments: String::new(),
                    name: name.to_owned(),
                    working_dir: None,
                    icon_file: Some(icon_file.clone()),
                };
                create_custom_shortcut(&shortcut, &path).unwrap();
                let icon = IconCache::new().icon_now(&path, 32, 0).expect("an icon");
                let center = (icon.height() / 2 * icon.width() + icon.width() / 2) as usize * 4;
                centers.push(icon.pixels()[center..center + 4].to_vec());
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
        assert!(
            centers.iter().all(|pixel| *pixel == [255, 0, 255, 255]),
            "{centers:?}"
        );
    }

    /// A 32 px icon file, opaque magenta all over.
    fn magenta_icon() -> Vec<u8> {
        const SIDE: u32 = 32;
        let image_size = 40 + SIDE * SIDE * 4 + SIDE * 4;
        let mut file: Vec<u8> = [0u16, 1, 1]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        file.extend([SIDE as u8, SIDE as u8, 0, 0]);
        file.extend([1u16, 32].into_iter().flat_map(u16::to_le_bytes));
        file.extend([image_size, 22].into_iter().flat_map(u32::to_le_bytes));
        file.extend([40, SIDE, SIDE * 2].into_iter().flat_map(u32::to_le_bytes));
        file.extend([1u16, 32].into_iter().flat_map(u16::to_le_bytes));
        file.extend([0u8; 24]);
        for _ in 0..SIDE * SIDE {
            file.extend([255, 0, 255, 255]);
        }
        file.resize(file.len() + (SIDE * 4) as usize, 0);
        file
    }

    #[test]
    fn typed_paths_expand_variables_and_search_for_programs() {
        let windows = resolve_path(Path::new("%SystemRoot%")).expect("the Windows folder");
        assert!(windows.is_dir());
        let notepad = resolve_path(Path::new("notepad")).expect("notepad on the path");
        assert!(
            notepad
                .to_string_lossy()
                .to_lowercase()
                .ends_with("notepad.exe")
        );
        assert_eq!(resolve_path(Path::new(r"C:\no\such\thing.exe")), None);
    }
}
