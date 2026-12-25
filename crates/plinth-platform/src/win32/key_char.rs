//! The character a key press types, for the keyboard hook (`keyboard`), whose
//! thread gets no keyboard messages to read it from.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, GetKeyboardState, HKL, ToUnicodeEx,
    VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RMENU, VK_RSHIFT,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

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

/// The character a key produces under the current layout and modifiers, or
/// `None`. The hook's thread never receives keyboard messages, so
/// `GetKeyboardState` is frozen and its modifier bits cannot be trusted.
/// Each modifier is read from live key state and set or
/// cleared, so a released key cannot stay down. Caps Lock comes from
/// `GetKeyState`'s toggle bit: `GetAsyncKeyState`'s low bit is a separate,
/// unreliable "pressed since the last call" flag, not the toggle. `VK_MENU`
/// must be among the modifiers: layouts choose a character by the keys without
/// a side, so without it AltGr types nothing.
/// https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getasynckeystate
pub(crate) unsafe fn char_for(vk: u32) -> Option<char> {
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
    let layout = typing_layout();
    let mut buffer = [0u16; 8];
    // SAFETY: `state` and `buffer` are valid for the call; a dead key returns
    // a negative count and is ignored.
    let count = unsafe { ToUnicodeEx(vk, 0, &state, &mut buffer, 0, Some(layout)) };
    if count <= 0 {
        return None;
    }
    char::decode_utf16(buffer[..count as usize].iter().copied())
        .next()
        .and_then(Result::ok)
}

#[cfg(test)]
mod tests {
    use super::*;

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
