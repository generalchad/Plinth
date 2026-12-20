//! Which commands of Explorer's context menus arrange, so the desktop lock
//! (D57) can grey them: Cut, Delete, Rename, Paste, shortcuts, Undo, Redo,
//! and the New menu's new folder and files.
//!
//! The shell names a command only by a verb string, from a handler that can
//! be third-party code: it can fail, write nothing, or write garbage. Any
//! such answer means "not a verb we know", and the command stays usable.
//! Commands whose verb is not recognised stay enabled too; that is the limit
//! of this approach.

use std::ffi::c_void;

use windows::Win32::Foundation::WPARAM;
use windows::Win32::UI::Shell::{GCS_VERBA, GCS_VERBW, IContextMenu};
use windows::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GetMenuItemCount, GetMenuItemID, HMENU, IsMenu, MF_BYPOSITION, MF_GRAYED,
};
use windows::core::PSTR;

use super::shell_items::{SHELL_FIRST_ID, SHELL_LAST_ID};

/// The canonical verbs (`IContextMenu::GetCommandString` with `GCS_VERB`)
/// whose commands arrange, in lowercase: they make, remove, rename, or move
/// the desktop's files. `NewFolder` is `CMDSTR_NEWFOLDER`; the rest are the
/// verbs the shell's own handlers register.
/// <https://learn.microsoft.com/windows/win32/api/shobjidl_core/nf-shobjidl_core-icontextmenu-getcommandstring>
const ARRANGING_VERBS: [&str; 10] = [
    "cut",
    "delete",
    "rename",
    "paste",
    "pastelink",
    "link",
    "undo",
    "redo",
    "newfolder",
    "newlink",
];

/// The verb of the New menu's folder command. A popup holding it is the New
/// menu, whose document templates make files with no verb of their own.
const NEW_FOLDER_VERB: &str = "newfolder";

/// Room for a verb in characters, with the last kept as a terminator the
/// handler is never told about.
const VERB_BUFFER: usize = 64;

/// Whether the verb names a command that arranges. Verbs compare without
/// regard to case, as the shell's do.
fn arranges_verb(verb: &str) -> bool {
    ARRANGING_VERBS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(verb))
}

/// Whether `id` is one the shell was given to number its commands with.
/// Separators (0), submenus (`u32::MAX`), and Plinth's own entries are not.
fn is_shell_command(id: u32) -> bool {
    (SHELL_FIRST_ID..=SHELL_LAST_ID).contains(&id)
}

/// The text before the first NUL in the part of `buffer` a handler may
/// write, or `None` when it wrote nothing, or ran to the end without one.
fn text_before_nul<T: Copy + PartialEq + Default>(buffer: &[T]) -> Option<&[T]> {
    let writable = buffer.len().checked_sub(1)?;
    let end = buffer[..writable].iter().position(|&c| c == T::default())?;
    (end > 0).then(|| &buffer[..end])
}

/// The verb in a wide buffer a handler filled, if it left a usable one.
fn wide_verb(buffer: &[u16]) -> Option<String> {
    text_before_nul(buffer).map(String::from_utf16_lossy)
}

/// The verb in an ANSI buffer a handler filled, if it left a usable one.
fn ansi_verb(buffer: &[u8]) -> Option<String> {
    text_before_nul(buffer).map(|text| String::from_utf8_lossy(text).into_owned())
}

/// The canonical verb of command `offset` (its id less `SHELL_FIRST_ID`), or
/// `None` when the handler has none or misbehaves. The Unicode form is asked
/// first, then the ANSI one.
fn verb_of(shell: &IContextMenu, offset: u32) -> Option<String> {
    // Both buffers are zeroed and one character longer than the handler is
    // told, so the terminator is ours whatever it writes.
    let room = (VERB_BUFFER - 1) as u32;
    let mut wide = [0u16; VERB_BUFFER];
    // SAFETY: `shell` is a live interface; the buffer is writable for `room`
    // characters (`GCS_VERBW` counts characters), and the preserved
    // parameter is null as the method requires.
    // https://learn.microsoft.com/windows/win32/api/shobjidl_core/nf-shobjidl_core-icontextmenu-getcommandstring
    let asked = unsafe {
        shell.GetCommandString(
            offset as usize,
            GCS_VERBW,
            None,
            PSTR(wide.as_mut_ptr().cast()),
            room,
        )
    };
    wide[VERB_BUFFER - 1] = 0;
    if asked.is_ok()
        && let Some(verb) = wide_verb(&wide)
    {
        return Some(verb);
    }
    let mut ansi = [0u8; VERB_BUFFER];
    // SAFETY: as above, with `GCS_VERBA` counting bytes.
    let asked = unsafe {
        shell.GetCommandString(
            offset as usize,
            GCS_VERBA,
            None,
            PSTR(ansi.as_mut_ptr()),
            room,
        )
    };
    ansi[VERB_BUFFER - 1] = 0;
    asked.ok().and_then(|()| ansi_verb(&ansi))
}

/// Whether command `id` (as the menu returned it) is one the lock refuses,
/// for a last check before it runs.
pub(super) fn command_arranges(shell: &IContextMenu, id: u32) -> bool {
    is_shell_command(id)
        && verb_of(shell, id - SHELL_FIRST_ID).is_some_and(|verb| arranges_verb(&verb))
}

/// What one position of a popup holds, as far as greying is concerned.
#[derive(Debug, PartialEq, Eq)]
enum Slot {
    /// A separator, a submenu, or one of Plinth's own entries.
    Other,
    /// A shell command with this verb, if it has a known one.
    Command(Option<String>),
}

/// Which slots to grey: the commands with an arranging verb, and every
/// command when the popup holds the new-folder verb, since it is then the
/// New menu and its templates make files.
fn grey_flags(slots: &[Slot]) -> Vec<bool> {
    let is_new_menu = slots.iter().any(|slot| {
        matches!(slot, Slot::Command(Some(verb)) if verb.eq_ignore_ascii_case(NEW_FOLDER_VERB))
    });
    slots
        .iter()
        .map(|slot| match slot {
            Slot::Other => false,
            Slot::Command(_) if is_new_menu => true,
            Slot::Command(verb) => verb.as_deref().is_some_and(arranges_verb),
        })
        .collect()
}

/// Greys the shell commands of `menu` from position `from` on whose verb,
/// from `verb_of`, arranges. `verb_of` is asked only for commands the shell
/// numbered, with their offset.
///
/// # Safety
/// `menu` must be a live menu that nothing else changes meanwhile.
unsafe fn grey_with(menu: HMENU, from: u32, verb_of: &dyn Fn(u32) -> Option<String>) {
    // SAFETY: `menu` is live per the caller. Positions are read once and
    // enabling an item changes none.
    // https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-enablemenuitem
    unsafe {
        let count = GetMenuItemCount(Some(menu)).max(0) as u32;
        let slots: Vec<Slot> = (from..count)
            .map(|pos| {
                // A submenu reports `u32::MAX`, a separator 0.
                let id = GetMenuItemID(menu, pos as i32);
                if is_shell_command(id) {
                    Slot::Command(verb_of(id - SHELL_FIRST_ID))
                } else {
                    Slot::Other
                }
            })
            .collect();
        for (pos, grey) in (from..count).zip(grey_flags(&slots)) {
            if grey {
                let _ = EnableMenuItem(menu, pos, MF_BYPOSITION | MF_GRAYED);
            }
        }
    }
}

/// Greys the arranging commands of `shell`'s menu `menu` from position
/// `from` on, once the shell filled it.
///
/// # Safety
/// `menu` must be a live menu that nothing else changes meanwhile.
pub(super) unsafe fn grey_arranging(menu: HMENU, from: u32, shell: &IContextMenu) {
    // SAFETY: the caller's contract.
    unsafe { grey_with(menu, from, &|offset| verb_of(shell, offset)) }
}

/// Greys a submenu the shell filled as it opened (`WM_INITMENUPOPUP`, whose
/// `wParam` is the menu), such as New. The message can come from anyone, so
/// the handle is checked first.
/// https://learn.microsoft.com/windows/win32/menurc/wm-initmenupopup
pub(super) fn grey_opened_popup(wparam: WPARAM, shell: &IContextMenu) {
    let popup = HMENU(wparam.0 as *mut c_void);
    // SAFETY: `IsMenu` accepts any handle; the menu is live while the shell
    // is told it opens, and nothing else changes it meanwhile.
    // https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-ismenu
    unsafe {
        if IsMenu(popup).as_bool() {
            grey_arranging(popup, 0, shell);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use windows::Win32::Foundation::E_NOTIMPL;
    use windows::Win32::UI::Shell::{CMINVOKECOMMANDINFO, IContextMenu_Impl};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetMenuState, MENU_ITEM_FLAGS, MF_POPUP,
        MF_SEPARATOR, MF_STRING,
    };
    use windows::core::{HRESULT, PCWSTR};

    use super::*;

    #[test]
    fn verbs_compare_without_regard_to_case() {
        for verb in [
            "cut",
            "Delete",
            "RENAME",
            "paste",
            "PasteLink",
            "link",
            "Undo",
            "redo",
            "NewFolder",
            "newlink",
        ] {
            assert!(arranges_verb(verb), "{verb}");
        }
        for verb in [
            "open",
            "copy",
            "properties",
            "refresh",
            "",
            "cutt",
            "dele",
            " delete",
            "delete\0",
        ] {
            assert!(!arranges_verb(verb), "{verb:?}");
        }
    }

    #[test]
    fn only_numbered_shell_commands_are_asked_about() {
        assert!(!is_shell_command(0), "a separator");
        assert!(!is_shell_command(u32::MAX), "a submenu");
        assert!(!is_shell_command(1), "one of Plinth's");
        assert!(!is_shell_command(SHELL_FIRST_ID - 1));
        assert!(is_shell_command(SHELL_FIRST_ID));
        assert!(is_shell_command(SHELL_LAST_ID));
        assert!(!is_shell_command(SHELL_LAST_ID + 1));
    }

    #[test]
    fn text_is_a_verb_only_when_terminated_inside_the_writable_part() {
        let wide = |text: &str, size: usize| {
            let mut buffer = vec![0u16; size];
            for (slot, unit) in buffer.iter_mut().zip(text.encode_utf16()) {
                *slot = unit;
            }
            buffer
        };
        assert_eq!(wide_verb(&wide("Delete", 8)).as_deref(), Some("Delete"));
        assert_eq!(wide_verb(&wide("", 8)), None, "nothing written");
        assert_eq!(wide_verb(&wide("abcdef", 8)).as_deref(), Some("abcdef"));
        // Seven units fill the part a handler may write: no terminator.
        assert_eq!(wide_verb(&wide("abcdefg", 8)), None, "ran to the end");
        assert_eq!(wide_verb(&wide("abcdefgh", 8)), None);
        assert_eq!(wide_verb(&[]), None);
        assert_eq!(wide_verb(&[0]), None);
        assert_eq!(wide_verb(&[0xD800, 0, 0]), Some("\u{FFFD}".to_owned()));
        assert_eq!(ansi_verb(b"cut\0\0").as_deref(), Some("cut"));
        assert_eq!(ansi_verb(b"\0\0\0"), None);
        assert_eq!(ansi_verb(b"abcd"), None);
        assert_eq!(
            ansi_verb(&[0xFF, 0xFE, 0, 0]),
            Some("\u{FFFD}\u{FFFD}".into())
        );
    }

    fn cmd(verb: &str) -> Slot {
        Slot::Command(Some(verb.to_owned()))
    }

    #[test]
    fn a_command_is_greyed_by_its_verb_and_other_slots_never() {
        let slots = [
            Slot::Other,
            cmd("open"),
            cmd("Cut"),
            Slot::Command(None),
            cmd("copy"),
            cmd("DELETE"),
            Slot::Other,
        ];
        assert_eq!(
            grey_flags(&slots),
            [false, false, true, false, false, true, false]
        );
        assert!(grey_flags(&[]).is_empty());
    }

    #[test]
    fn the_new_menu_is_greyed_whole_by_its_folder_verb() {
        let slots = [
            cmd("NewFolder"),
            cmd("NewLink"),
            Slot::Other,
            Slot::Command(None),
            cmd("Text Document"),
        ];
        assert_eq!(grey_flags(&slots), [true, true, false, true, true]);
        // Without the folder verb, unknown commands stay usable.
        assert_eq!(
            grey_flags(&[cmd("Text Document"), Slot::Command(None)]),
            [false, false]
        );
    }

    /// Builds a popup from `(flags, id, label)` rows. A submenu row's id is
    /// the handle of a new empty popup.
    fn popup(rows: &[(MENU_ITEM_FLAGS, usize)]) -> HMENU {
        // SAFETY: the test owns the untracked popup; every call gets a live
        // handle and a NUL-terminated label that outlives it.
        unsafe {
            let menu = CreatePopupMenu().unwrap();
            let label = windows::core::w!("x");
            for &(flags, id) in rows {
                if flags.0 & MF_POPUP.0 != 0 {
                    let sub = CreatePopupMenu().unwrap();
                    AppendMenuW(menu, flags, sub.0 as usize, PCWSTR(label.as_ptr())).unwrap();
                } else if flags.0 & MF_SEPARATOR.0 != 0 {
                    AppendMenuW(menu, flags, 0, PCWSTR::null()).unwrap();
                } else {
                    AppendMenuW(menu, flags, id, PCWSTR(label.as_ptr())).unwrap();
                }
            }
            menu
        }
    }

    fn grayed(menu: HMENU) -> Vec<bool> {
        // SAFETY: `menu` is live; positions are below the count.
        unsafe {
            (0..GetMenuItemCount(Some(menu)) as u32)
                .map(|pos| {
                    // The system reports a separator as greyed.
                    let state = GetMenuState(menu, pos, MF_BYPOSITION);
                    state & MF_SEPARATOR.0 == 0 && state & MF_GRAYED.0 != 0
                })
                .collect()
        }
    }

    const SHELL: usize = SHELL_FIRST_ID as usize;

    #[test]
    fn greying_by_position_touches_only_arranging_shell_commands() {
        let menu = popup(&[
            (MF_STRING, 1),
            (MF_STRING, 2),
            (MF_SEPARATOR, 0),
            (MF_STRING, SHELL),
            (MF_STRING, SHELL + 1),
            (MF_POPUP | MF_STRING, 0),
            (MF_STRING, SHELL + 2),
            (MF_STRING, SHELL + 3),
        ]);
        let asked = RefCell::new(Vec::new());
        let verbs = |offset: u32| {
            asked.borrow_mut().push(offset);
            match offset {
                0 => Some("open".to_owned()),
                1 => Some("cut".to_owned()),
                2 => Some("Delete".to_owned()),
                _ => None,
            }
        };
        // SAFETY: the test's own live popup, which nothing else changes.
        unsafe {
            grey_with(menu, 2, &verbs);
            let states = grayed(menu);
            DestroyMenu(menu).unwrap();
            assert_eq!(
                states,
                [false, false, false, false, true, false, true, false]
            );
        }
        assert_eq!(
            *asked.borrow(),
            [0, 1, 2, 3],
            "never a separator, a submenu, or an app id"
        );
    }

    #[test]
    fn greying_starts_where_the_shell_entries_do() {
        let menu = popup(&[(MF_STRING, SHELL), (MF_STRING, SHELL + 1)]);
        let verbs = |_: u32| Some("cut".to_owned());
        // SAFETY: the test's own live popup.
        unsafe {
            grey_with(menu, 1, &verbs);
            let states = grayed(menu);
            DestroyMenu(menu).unwrap();
            assert_eq!(states, [false, true], "an earlier entry is left alone");
        }
    }

    #[test]
    fn a_popup_with_the_new_folder_verb_is_greyed_whole() {
        let menu = popup(&[
            (MF_STRING, SHELL),
            (MF_STRING, SHELL + 1),
            (MF_SEPARATOR, 0),
            (MF_STRING, SHELL + 2),
            (MF_STRING, 5),
        ]);
        let verbs = |offset: u32| (offset == 0).then(|| "NewFolder".to_owned());
        // SAFETY: the test's own live popup.
        unsafe {
            grey_with(menu, 0, &verbs);
            let states = grayed(menu);
            DestroyMenu(menu).unwrap();
            assert_eq!(states, [true, true, false, true, false]);
        }
    }

    /// What a fake handler does when asked for a verb.
    #[derive(Clone, Copy)]
    enum Answer {
        /// Writes this Unicode verb.
        Wide(&'static str),
        /// Fails the Unicode form and writes this ANSI verb.
        Ansi(&'static str),
        /// Fails both forms.
        Fails,
        /// Reports success and writes nothing.
        Silent,
        /// Fills every character it is given with no terminator.
        Fills,
    }

    #[windows_core::implement(IContextMenu)]
    struct FakeHandler {
        answers: Vec<Answer>,
        /// The `cchmax` of every request, to show the terminator is spared.
        room: RefCell<Vec<u32>>,
        asked: Cell<usize>,
    }

    impl IContextMenu_Impl for FakeHandler_Impl {
        fn QueryContextMenu(&self, _: HMENU, _: u32, _: u32, _: u32, _: u32) -> HRESULT {
            HRESULT(0)
        }

        fn InvokeCommand(&self, _: *const CMINVOKECOMMANDINFO) -> windows_core::Result<()> {
            Ok(())
        }

        fn GetCommandString(
            &self,
            offset: usize,
            kind: u32,
            _: *const u32,
            name: PSTR,
            room: u32,
        ) -> windows_core::Result<()> {
            self.asked.set(self.asked.get() + 1);
            self.room.borrow_mut().push(room);
            let wide = kind == GCS_VERBW;
            let write = |text: &str| {
                // SAFETY: the caller's buffer holds `room` writable units
                // plus the terminator it keeps for itself.
                unsafe {
                    if wide {
                        let out = name.0.cast::<u16>();
                        for (index, unit) in text.encode_utf16().take(room as usize).enumerate() {
                            out.add(index).write(unit);
                        }
                    } else {
                        for (index, byte) in text.bytes().take(room as usize).enumerate() {
                            name.0.add(index).write(byte);
                        }
                    }
                }
            };
            match self.answers.get(offset).copied().unwrap_or(Answer::Fails) {
                Answer::Wide(text) if wide => {
                    write(text);
                    Ok(())
                }
                Answer::Wide(_) | Answer::Fails => Err(E_NOTIMPL.into()),
                Answer::Ansi(text) if !wide => {
                    write(text);
                    Ok(())
                }
                Answer::Ansi(_) => Err(E_NOTIMPL.into()),
                Answer::Silent => Ok(()),
                Answer::Fills => {
                    write(&"a".repeat(room as usize));
                    Ok(())
                }
            }
        }
    }

    fn handler(answers: &[Answer]) -> (IContextMenu, windows_core::ComObject<FakeHandler>) {
        let object = windows_core::ComObject::new(FakeHandler {
            answers: answers.to_vec(),
            room: RefCell::new(Vec::new()),
            asked: Cell::new(0),
        });
        (object.to_interface(), object)
    }

    #[test]
    fn a_verb_is_read_in_either_form_and_misbehaving_handlers_give_none() {
        let (shell, object) = handler(&[
            Answer::Wide("Delete"),
            Answer::Ansi("cut"),
            Answer::Fails,
            Answer::Silent,
            Answer::Fills,
        ]);
        assert_eq!(verb_of(&shell, 0).as_deref(), Some("Delete"));
        assert_eq!(verb_of(&shell, 1).as_deref(), Some("cut"), "the ANSI form");
        for offset in [2, 3, 4, 5] {
            assert_eq!(verb_of(&shell, offset), None, "{offset}");
        }
        // The handler is told one character less than the buffer holds.
        assert!(
            object
                .room
                .borrow()
                .iter()
                .all(|&room| room as usize == VERB_BUFFER - 1)
        );
    }

    #[test]
    fn a_chosen_command_is_checked_by_its_verb_and_only_if_the_shell_numbered_it() {
        let (shell, object) =
            handler(&[Answer::Wide("rename"), Answer::Wide("open"), Answer::Fails]);
        assert!(command_arranges(&shell, SHELL_FIRST_ID));
        assert!(!command_arranges(&shell, SHELL_FIRST_ID + 1));
        assert!(!command_arranges(&shell, SHELL_FIRST_ID + 2), "unknown");
        let before = object.asked.get();
        for id in [0, 5, u32::MAX, SHELL_LAST_ID + 1] {
            assert!(!command_arranges(&shell, id));
        }
        assert_eq!(object.asked.get(), before, "never asked about those");
    }
}
