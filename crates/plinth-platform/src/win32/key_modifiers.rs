//! The modifiers held with a key press, for the keyboard hook (`keyboard`).

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LMENU, VK_LWIN, VK_RMENU, VK_RWIN, VK_SHIFT,
};

/// Whether a key is currently held.
pub(crate) fn key_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: plain key-state query.
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

/// The modifier keys that are down, before `Mods` says what they mean.
#[derive(Clone, Copy, Debug, Default)]
struct HeldKeys {
    ctrl: bool,
    shift: bool,
    left_alt: bool,
    right_alt: bool,
    win: bool,
}

impl HeldKeys {
    fn current() -> Self {
        Self {
            ctrl: key_down(VK_CONTROL),
            shift: key_down(VK_SHIFT),
            left_alt: key_down(VK_LMENU),
            right_alt: key_down(VK_RMENU),
            win: key_down(VK_LWIN) || key_down(VK_RWIN),
        }
    }
}

/// The modifiers held with a key. Windows sends AltGr as Ctrl with right Alt;
/// here it is `altgr` alone, with `ctrl` and `alt` clear, so a character typed
/// with it is never taken for a shortcut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mods {
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) alt: bool,
    pub(crate) win: bool,
    pub(crate) altgr: bool,
}

impl Mods {
    pub(crate) fn current() -> Self {
        Self::from_held(HeldKeys::current())
    }

    /// Ctrl with left Alt stays a shortcut, though Windows types with it too.
    fn from_held(held: HeldKeys) -> Self {
        let altgr = held.ctrl && held.right_alt && !held.left_alt && !held.win;
        Self {
            ctrl: held.ctrl && !altgr,
            shift: held.shift,
            alt: (held.left_alt || held.right_alt) && !altgr,
            win: held.win,
            altgr,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ctrl_with_right_alt_is_altgr() {
        let plain = Mods::default();
        let ctrl = Mods {
            ctrl: true,
            ..plain
        };
        let alt = Mods { alt: true, ..plain };
        let altgr = Mods {
            altgr: true,
            ..plain
        };
        let held = |ctrl, left_alt, right_alt| HeldKeys {
            ctrl,
            left_alt,
            right_alt,
            ..HeldKeys::default()
        };
        let ctrl_alt = Mods { alt: true, ..ctrl };
        for (keys, expected) in [
            (held(false, false, false), plain),
            (held(true, false, false), ctrl),
            (held(false, true, false), alt),
            (held(false, false, true), alt),
            (held(true, false, true), altgr),
            (held(true, true, false), ctrl_alt),
            (held(true, true, true), ctrl_alt),
        ] {
            assert_eq!(Mods::from_held(keys), expected, "{keys:?}");
            let shifted = HeldKeys {
                shift: true,
                ..keys
            };
            let expected_shifted = Mods {
                shift: true,
                ..expected
            };
            assert_eq!(Mods::from_held(shifted), expected_shifted, "{shifted:?}");
        }
        let with_win = HeldKeys {
            win: true,
            ..held(true, false, true)
        };
        assert_eq!(
            Mods::from_held(with_win),
            Mods {
                win: true,
                ..ctrl_alt
            }
        );
    }
}
