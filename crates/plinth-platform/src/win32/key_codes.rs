//! Posted key-code constants and pure decoders for the keyboard hook.

use crate::edit::{EditKey, MoveDir};
use crate::input::{ClipboardAction, NavDir, NavKey, SelectionKey};

pub(crate) const SEL_OPEN: usize = 0;
pub(crate) const SEL_CLEAR: usize = 1;
pub(crate) const SEL_PERMANENT_DELETE: usize = 2;
pub(crate) const SEL_REFRESH: usize = 3;
pub(crate) const SEL_MENU: usize = 4;
pub(crate) const SEL_HOME: usize = 5;
pub(crate) const SEL_END: usize = 6;
pub(crate) const SEL_PAGE_UP: usize = 7;
pub(crate) const SEL_PAGE_DOWN: usize = 8;
pub(crate) const SEL_ZOOM_IN: usize = 9;
pub(crate) const SEL_ZOOM_OUT: usize = 10;
pub(crate) const SEL_ZOOM_RESET: usize = 11;
pub(crate) const SEL_UNDO: usize = 12;
pub(crate) const SEL_REDO: usize = 13;
/// Ctrl+Shift+1 through 8: Explorer's view keys.
pub(crate) const SEL_VIEW_1: usize = 14;
pub(crate) const SEL_VIEW_2: usize = 15;
pub(crate) const SEL_VIEW_3: usize = 16;
pub(crate) const SEL_VIEW_4: usize = 17;
pub(crate) const SEL_VIEW_5: usize = 18;
pub(crate) const SEL_VIEW_6: usize = 19;
pub(crate) const SEL_VIEW_7: usize = 20;
pub(crate) const SEL_VIEW_8: usize = 21;
pub(crate) const SEL_BACK: usize = 22;
pub(crate) const SEL_FIND: usize = 23;
pub(crate) const SEL_PEEK: usize = 24;
pub(crate) const SEL_CYCLE_SURFACE_NEXT: usize = 25;
pub(crate) const SEL_CYCLE_SURFACE_PREV: usize = 26;
pub(crate) const SEL_CYCLE_TAB_NEXT: usize = 27;
pub(crate) const SEL_CYCLE_TAB_PREV: usize = 28;
pub(crate) const SEL_JUMP_LEFT: usize = 29;
pub(crate) const SEL_JUMP_RIGHT: usize = 30;
pub(crate) const SEL_JUMP_UP: usize = 31;
pub(crate) const SEL_JUMP_DOWN: usize = 32;

/// Direction codes packed into `NAV_KEY`'s wParam low bits.
pub(crate) const NAV_LEFT: usize = 0;
pub(crate) const NAV_RIGHT: usize = 1;
pub(crate) const NAV_UP: usize = 2;
pub(crate) const NAV_DOWN: usize = 3;
/// Shift: extend the selection along the move.
pub(crate) const NAV_EXTEND: usize = 1 << 2;
/// Ctrl: move only the focus, leaving the selection.
pub(crate) const NAV_FOCUS: usize = 1 << 3;

pub(crate) const ACTION_COPY: usize = 0;
pub(crate) const ACTION_CUT: usize = 1;
pub(crate) const ACTION_PASTE: usize = 2;

pub(crate) const KIND_CHAR: usize = 0;
pub(crate) const KIND_BACKSPACE: usize = 1;
pub(crate) const KIND_DELETE: usize = 2;
pub(crate) const KIND_LEFT: usize = 3;
pub(crate) const KIND_RIGHT: usize = 4;
pub(crate) const KIND_HOME: usize = 5;
pub(crate) const KIND_END: usize = 6;
pub(crate) const KIND_SELECT_LEFT: usize = 7;
pub(crate) const KIND_SELECT_RIGHT: usize = 8;
pub(crate) const KIND_SELECT_HOME: usize = 9;
pub(crate) const KIND_SELECT_END: usize = 10;
pub(crate) const KIND_SELECT_ALL: usize = 11;
pub(crate) const KIND_COMMIT: usize = 12;
pub(crate) const KIND_CANCEL: usize = 13;
pub(crate) const KIND_BACKSPACE_WORD: usize = 14;
pub(crate) const KIND_DELETE_WORD: usize = 15;
pub(crate) const KIND_WORD_LEFT: usize = 16;
pub(crate) const KIND_WORD_RIGHT: usize = 17;
pub(crate) const KIND_SELECT_WORD_LEFT: usize = 18;
pub(crate) const KIND_SELECT_WORD_RIGHT: usize = 19;
pub(crate) const KIND_BLUR: usize = 20;
pub(crate) const KIND_COPY: usize = 21;
pub(crate) const KIND_CUT: usize = 22;
pub(crate) const KIND_PASTE: usize = 23;
pub(crate) const KIND_UP: usize = 24;
pub(crate) const KIND_DOWN: usize = 25;
pub(crate) const KIND_COMMIT_SHIFT: usize = 26;
pub(crate) const KIND_TAB: usize = 27;
pub(crate) const KIND_SHIFT_TAB: usize = 28;

/// Decodes a posted `NAV_KEY` wParam into a `NavKey`.
pub(crate) fn nav_key(action: usize) -> Option<NavKey> {
    let dir = match action & 0x3 {
        NAV_LEFT => NavDir::Left,
        NAV_RIGHT => NavDir::Right,
        NAV_UP => NavDir::Up,
        NAV_DOWN => NavDir::Down,
        _ => return None,
    };
    Some(NavKey {
        dir,
        extend: action & NAV_EXTEND != 0,
        focus: action & NAV_FOCUS != 0,
    })
}

/// Decodes a posted `EDIT_KEY` message back into an `EditKey`.
pub(crate) fn decode(kind: usize, character: isize) -> Option<EditKey> {
    Some(match kind {
        KIND_CHAR => EditKey::Char(char::from_u32(character as u32)?),
        KIND_BACKSPACE => EditKey::Backspace,
        KIND_DELETE => EditKey::Delete,
        KIND_LEFT => EditKey::Move {
            dir: MoveDir::Left,
            select: false,
        },
        KIND_RIGHT => EditKey::Move {
            dir: MoveDir::Right,
            select: false,
        },
        KIND_HOME => EditKey::Move {
            dir: MoveDir::Home,
            select: false,
        },
        KIND_END => EditKey::Move {
            dir: MoveDir::End,
            select: false,
        },
        KIND_SELECT_LEFT => EditKey::Move {
            dir: MoveDir::Left,
            select: true,
        },
        KIND_SELECT_RIGHT => EditKey::Move {
            dir: MoveDir::Right,
            select: true,
        },
        KIND_SELECT_HOME => EditKey::Move {
            dir: MoveDir::Home,
            select: true,
        },
        KIND_SELECT_END => EditKey::Move {
            dir: MoveDir::End,
            select: true,
        },
        KIND_SELECT_ALL => EditKey::SelectAll,
        KIND_COMMIT => EditKey::Commit,
        KIND_CANCEL => EditKey::Cancel,
        KIND_BACKSPACE_WORD => EditKey::BackspaceWord,
        KIND_DELETE_WORD => EditKey::DeleteWord,
        KIND_WORD_LEFT => EditKey::Move {
            dir: MoveDir::WordLeft,
            select: false,
        },
        KIND_WORD_RIGHT => EditKey::Move {
            dir: MoveDir::WordRight,
            select: false,
        },
        KIND_SELECT_WORD_LEFT => EditKey::Move {
            dir: MoveDir::WordLeft,
            select: true,
        },
        KIND_SELECT_WORD_RIGHT => EditKey::Move {
            dir: MoveDir::WordRight,
            select: true,
        },
        KIND_BLUR => EditKey::Blur,
        KIND_COPY => EditKey::Copy,
        KIND_CUT => EditKey::Cut,
        KIND_PASTE => EditKey::Paste,
        KIND_UP => EditKey::MoveUp,
        KIND_DOWN => EditKey::MoveDown,
        KIND_COMMIT_SHIFT => EditKey::CommitShift,
        KIND_TAB => EditKey::Tab { reverse: false },
        KIND_SHIFT_TAB => EditKey::Tab { reverse: true },
        _ => return None,
    })
}

/// Decodes a posted `CLIPBOARD_KEY` wParam into a clipboard action.
pub(crate) fn clipboard_action(action: usize) -> Option<ClipboardAction> {
    Some(match action {
        ACTION_COPY => ClipboardAction::Copy,
        ACTION_CUT => ClipboardAction::Cut,
        ACTION_PASTE => ClipboardAction::Paste,
        _ => return None,
    })
}

/// Decodes a posted `SELECTION_KEY` wParam into a selection key.
pub(crate) fn selection_key(action: usize) -> Option<SelectionKey> {
    Some(match action {
        SEL_OPEN => SelectionKey::Open,
        SEL_CLEAR => SelectionKey::Clear,
        SEL_PERMANENT_DELETE => SelectionKey::PermanentDelete,
        SEL_REFRESH => SelectionKey::Refresh,
        SEL_MENU => SelectionKey::Menu,
        SEL_HOME => SelectionKey::Home,
        SEL_END => SelectionKey::End,
        SEL_PAGE_UP => SelectionKey::PageUp,
        SEL_PAGE_DOWN => SelectionKey::PageDown,
        SEL_ZOOM_IN => SelectionKey::ZoomIn,
        SEL_ZOOM_OUT => SelectionKey::ZoomOut,
        SEL_ZOOM_RESET => SelectionKey::ZoomReset,
        SEL_UNDO => SelectionKey::Undo,
        SEL_REDO => SelectionKey::Redo,
        SEL_VIEW_1 => SelectionKey::View(1),
        SEL_VIEW_2 => SelectionKey::View(2),
        SEL_VIEW_3 => SelectionKey::View(3),
        SEL_VIEW_4 => SelectionKey::View(4),
        SEL_VIEW_5 => SelectionKey::View(5),
        SEL_VIEW_6 => SelectionKey::View(6),
        SEL_VIEW_7 => SelectionKey::View(7),
        SEL_VIEW_8 => SelectionKey::View(8),
        SEL_BACK => SelectionKey::Back,
        SEL_FIND => SelectionKey::Find,
        SEL_PEEK => SelectionKey::Peek,
        SEL_CYCLE_SURFACE_NEXT => SelectionKey::CycleSurfaceNext,
        SEL_CYCLE_SURFACE_PREV => SelectionKey::CycleSurfacePrev,
        SEL_CYCLE_TAB_NEXT => SelectionKey::CycleTabNext,
        SEL_CYCLE_TAB_PREV => SelectionKey::CycleTabPrev,
        SEL_JUMP_LEFT => SelectionKey::JumpSurface(NavDir::Left),
        SEL_JUMP_RIGHT => SelectionKey::JumpSurface(NavDir::Right),
        SEL_JUMP_UP => SelectionKey::JumpSurface(NavDir::Up),
        SEL_JUMP_DOWN => SelectionKey::JumpSurface(NavDir::Down),
        _ => return None,
    })
}
