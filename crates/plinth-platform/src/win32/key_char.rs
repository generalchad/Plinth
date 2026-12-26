//! The text a key press types, for the keyboard hook (`keyboard`), whose
//! thread gets no keyboard messages to read it from.
//!
//! A dead key, such as ^ on a German keyboard, types nothing by itself: it
//! puts its accent on the next character. `ToUnicodeEx` normally remembers it
//! in state that other callers share, and the hook sees keys that are not
//! Plinth's, so a press is only looked up, which leaves that state alone. The
//! dead key is kept here instead, and translated together with the press that
//! follows it.
//! https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-tounicodeex

use std::cell::Cell;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, GetKeyboardState, HKL, ToUnicodeEx,
    VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_SHIFT, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// `ToUnicodeEx` flags: look a key up and leave Windows' dead key alone
/// (Windows 10 version 1607 and later).
const LOOK_UP: u32 = 1 << 2;
/// `ToUnicodeEx` flags: translate a key as typing it would.
const TRANSLATE: u32 = 0;
/// How many times Space is translated to end a run of dead keys.
const MAX_SPACES: usize = 4;

/// The characters one press types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Text {
    units: [u16; 8],
    len: usize,
}

impl Text {
    pub(crate) fn chars(&self) -> impl Iterator<Item = char> {
        char::decode_utf16(self.units.into_iter().take(self.len))
            .filter_map(Result::ok)
            .filter(|c| !c.is_control())
    }
}

/// What a press types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Typed {
    /// No text: a modifier, a function key, or a control character.
    Nothing,
    /// A dead key, kept for the next press.
    Kept,
    Text(Text),
}

/// A key press as a keyboard layout sees it.
#[derive(Clone, Copy, Debug)]
struct Stroke {
    vk: u32,
    /// Each key's status byte.
    keys: [u8; 256],
    layout: HKL,
}

/// A dead key waiting for the character it changes.
#[derive(Clone, Copy, Debug)]
struct DeadKey {
    stroke: Stroke,
    /// What the hook was on for: a dead key typed for one edit or space must
    /// not reach the next.
    modes: u8,
}

thread_local! {
    // Thread state: only the hook procedure, on the hook thread, types. A hook
    // procedure gets no context. `Press::new` empties it at the next press.
    static KEPT: Cell<Option<DeadKey>> = const { Cell::new(None) };
}

/// A key press, with the dead key typed before it.
pub(crate) struct Press {
    pub(crate) vk: u32,
    modes: u8,
    dead: Option<DeadKey>,
}

impl Press {
    /// Takes the kept dead key, so a press that types nothing forgets it.
    /// `modes` are the hook's modes at the press.
    pub(crate) fn new(vk: u32, modes: u8) -> Self {
        let kept = KEPT.take();
        if chooses_a_character(vk) {
            KEPT.set(kept);
            return Self {
                vk,
                modes,
                dead: None,
            };
        }
        Self {
            vk,
            modes,
            dead: kept.filter(|dead| dead.modes == modes),
        }
    }

    /// What the press types under the current layout and modifiers.
    pub(crate) fn typed(&self) -> Typed {
        let Some(stroke) = Stroke::now(self.vk) else {
            return Typed::Nothing;
        };
        let dead = self.dead.filter(|dead| dead.stroke.layout == stroke.layout);
        let (count, text) = stroke.translate(LOOK_UP);
        match step(count, &text, dead.is_some()) {
            Step::Pass => Typed::Nothing,
            Step::Keep => {
                KEPT.set(Some(DeadKey {
                    stroke,
                    modes: self.modes,
                }));
                Typed::Kept
            }
            Step::Type => Typed::Text(dead.map_or(text, |dead| dead.stroke.then(&stroke))),
        }
    }
}

/// Whether `vk` only chooses which character another key types, so it may
/// come between a dead key and its letter. AltGr is left Ctrl and right Alt.
fn chooses_a_character(vk: u32) -> bool {
    [
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_RMENU,
        VK_CAPITAL,
    ]
    .iter()
    .any(|key| vk == key.0 as u32)
}

/// What to do with a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Pass,
    /// Keep it as the dead key for the next press.
    Keep,
    /// Type it, after the dead key if there is one.
    Type,
}

/// `count` and `text` are what the lookup gave: `ToUnicodeEx` counts a dead
/// key as negative. A second dead key types both, as Windows does.
fn step(count: i32, text: &Text, after_dead_key: bool) -> Step {
    if count < 0 {
        return if after_dead_key {
            Step::Type
        } else {
            Step::Keep
        };
    }
    if text.chars().next().is_some() {
        Step::Type
    } else {
        Step::Pass
    }
}

/// Sets or clears one status bit for `key` in a keyboard-state array.
fn set_bit(state: &mut [u8; 256], key: VIRTUAL_KEY, mask: u8, on: bool) {
    let byte = &mut state[key.0 as usize];
    if on {
        *byte |= mask;
    } else {
        *byte &= !mask;
    }
}

/// The keyboard layout the user is typing in: that of the foreground window's
/// thread. The hook's own thread owns no window, so its layout need not
/// follow the one the user switches to.
/// https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getkeyboardlayout
fn typing_layout() -> HKL {
    // SAFETY: plain queries. No foreground window gives thread 0, which
    // names the calling thread, as does the fallback.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let layout = GetKeyboardLayout(thread);
        if layout.0.is_null() {
            GetKeyboardLayout(0)
        } else {
            layout
        }
    }
}

/// Each key's status byte as `vk` goes down. The hook's thread never receives
/// keyboard messages, so `GetKeyboardState` is frozen and its modifier bits
/// cannot be trusted. Each modifier is read from live key state and set or
/// cleared, so a released key cannot stay down. Caps Lock comes from
/// `GetKeyState`'s toggle bit: `GetAsyncKeyState`'s low bit is a separate,
/// unreliable "pressed since the last call" flag, not the toggle. `VK_MENU`
/// must be among the modifiers: layouts choose a character by the keys without
/// a side, so without it AltGr types nothing.
/// https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getasynckeystate
fn live_keys(vk: u32) -> Option<[u8; 256]> {
    let mut state = [0u8; 256];
    // SAFETY: `state` is a valid 256-byte buffer.
    unsafe { GetKeyboardState(&mut state) }.ok()?;
    state[(vk & 0xFF) as usize] |= 0x80;
    for key in [
        VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_MENU, VK_LMENU, VK_RMENU,
    ] {
        // SAFETY: plain key-state query.
        let down = unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
        set_bit(&mut state, key, 0x80, down);
    }
    // Caps Lock is a toggle: its state byte's low bit. Read it from
    // `GetKeyState`, whose low bit is the toggle, not the pressed bit.
    // SAFETY: plain key-state query.
    let caps = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0;
    set_bit(&mut state, VK_CAPITAL, 0x01, caps);
    Some(state)
}

impl Stroke {
    /// `vk` as it goes down now.
    fn now(vk: u32) -> Option<Self> {
        Some(Self {
            vk,
            keys: live_keys(vk)?,
            layout: typing_layout(),
        })
    }

    /// Space under the same layout, with nothing else held.
    fn space(&self) -> Self {
        let mut keys = [0; 256];
        set_bit(&mut keys, VK_SPACE, 0x80, true);
        Self {
            vk: VK_SPACE.0 as u32,
            keys,
            layout: self.layout,
        }
    }

    /// `ToUnicodeEx`'s count, negative for a dead key, and the text, empty
    /// unless the count is positive.
    fn translate(&self, flags: u32) -> (i32, Text) {
        let mut units = [0u16; 8];
        // SAFETY: the key states and `units` are valid for the call.
        let count =
            unsafe { ToUnicodeEx(self.vk, 0, &self.keys, &mut units, flags, Some(self.layout)) };
        let len = usize::try_from(count).unwrap_or(0).min(units.len());
        (count, Text { units, len })
    }

    /// The text of this dead key and then `next`. Both are translated back to
    /// back, and Space ends a run of dead keys, so Windows is left with none.
    fn then(&self, next: &Self) -> Text {
        self.translate(TRANSLATE);
        let (mut count, mut text) = next.translate(TRANSLATE);
        for _ in 0..MAX_SPACES {
            if count >= 0 {
                break;
            }
            (count, text) = next.space().translate(TRANSLATE);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_ESCAPE, VK_LWIN};

    use super::*;

    fn text(typed: &str) -> Text {
        let mut text = Text::default();
        for unit in typed.encode_utf16() {
            text.units[text.len] = unit;
            text.len += 1;
        }
        text
    }

    #[test]
    fn text_keeps_every_character_but_controls() {
        let chars = |typed| text(typed).chars().collect::<String>();
        assert_eq!(chars("^k"), "^k");
        assert_eq!(chars("🐢"), "🐢");
        assert_eq!(chars("\r"), "");
        assert_eq!(chars(""), "");
    }

    #[test]
    fn a_dead_key_waits_and_the_next_press_types_with_it() {
        let none = Text::default();
        assert_eq!(step(-1, &none, false), Step::Keep);
        assert_eq!(step(-1, &none, true), Step::Type, "two dead keys");
        assert_eq!(step(1, &text("e"), true), Step::Type);
        assert_eq!(step(1, &text("e"), false), Step::Type);
        for after_dead_key in [false, true] {
            assert_eq!(step(0, &none, after_dead_key), Step::Pass);
            assert_eq!(step(1, &text("\u{1b}"), after_dead_key), Step::Pass);
        }
    }

    #[test]
    fn a_kept_dead_key_lasts_one_press_in_the_same_modes() {
        const MODES: u8 = 1;
        let keep = || {
            let stroke = Stroke {
                vk: 0,
                keys: [0; 256],
                layout: HKL::default(),
            };
            KEPT.set(Some(DeadKey {
                stroke,
                modes: MODES,
            }));
        };
        let dead_key_for = |key: VIRTUAL_KEY, modes| Press::new(key.0 as u32, modes).dead.is_some();

        keep();
        // Shift and AltGr may come between the two.
        for key in [VK_LSHIFT, VK_LCONTROL, VK_RMENU, VK_CAPITAL] {
            assert!(!dead_key_for(key, MODES));
        }
        assert!(dead_key_for(VK_A, MODES));
        assert!(!dead_key_for(VK_A, MODES), "used up");

        for key in [VK_ESCAPE, VK_LWIN, VK_LMENU] {
            keep();
            Press::new(key.0 as u32, MODES);
            assert!(!dead_key_for(VK_A, MODES), "{key:?} forgets it");
        }

        keep();
        assert!(!dead_key_for(VK_A, MODES + 1), "typed for another edit");
        assert!(!dead_key_for(VK_A, MODES), "and gone");
    }

    #[test]
    fn set_bit_sets_and_clears_a_key_status_byte() {
        let mut state = [0u8; 256];
        set_bit(&mut state, VK_SHIFT, 0x80, true);
        assert_eq!(state[VK_SHIFT.0 as usize], 0x80);
        set_bit(&mut state, VK_SHIFT, 0x80, false);
        assert_eq!(state[VK_SHIFT.0 as usize], 0x00);
        set_bit(&mut state, VK_CAPITAL, 0x01, true);
        assert_eq!(state[VK_CAPITAL.0 as usize], 0x01);
        // Setting the pressed bit must not disturb the toggle bit and back.
        state[VK_CAPITAL.0 as usize] = 0x01;
        set_bit(&mut state, VK_CAPITAL, 0x80, true);
        assert_eq!(state[VK_CAPITAL.0 as usize], 0x81);
        set_bit(&mut state, VK_CAPITAL, 0x01, false);
        assert_eq!(state[VK_CAPITAL.0 as usize], 0x80);
    }
}
