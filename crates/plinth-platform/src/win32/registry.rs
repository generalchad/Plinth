//! Reading registry keys that hold a list of subkeys, such as the installed
//! apps or the OneDrive accounts.

use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, MAX_PATH};
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{PCWSTR, PWSTR};

/// Owned `HKEY` handle closed on drop.
pub(crate) struct RegKey(HKEY);

impl RegKey {
    pub(crate) fn open(parent: HKEY, subkey: PCWSTR) -> Option<Self> {
        let mut handle = HKEY::default();
        // SAFETY: `parent` is an open key or predefined hive, `subkey` is
        // NUL-terminated, and `handle` receives the opened key.
        let status = unsafe { RegOpenKeyExW(parent, subkey, None, KEY_READ, &mut handle) };
        (status == ERROR_SUCCESS).then_some(Self(handle))
    }

    pub(crate) fn child(&self, subkey: PCWSTR) -> Option<Self> {
        Self::open(self.0, subkey)
    }

    /// The names of its subkeys, each NUL-terminated for `child`.
    pub(crate) fn subkeys(&self) -> Vec<Vec<u16>> {
        let mut names = Vec::new();
        let mut buffer = vec![0u16; MAX_PATH as usize + 1];
        let mut index = 0u32;
        loop {
            let mut len = buffer.len() as u32;
            // SAFETY: `self.0` is an open key with `KEY_READ`, `buffer` is a
            // writable UTF-16 buffer of `len` elements.
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status == ERROR_MORE_DATA {
                buffer.resize(buffer.len() * 2, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                break;
            }
            let mut name = buffer[..len as usize].to_vec();
            name.push(0);
            names.push(name);
            index += 1;
        }
        names
    }

    pub(crate) fn string_value(&self, name: PCWSTR) -> Option<String> {
        let mut bytes = 0u32;
        // SAFETY: `self.0` is an open key, `name` is NUL-terminated; passing
        // `None` for `pvData` queries the required byte size.
        let status = unsafe {
            RegGetValueW(
                self.0,
                None,
                name,
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&mut bytes),
            )
        };
        if status != ERROR_SUCCESS || bytes < 2 {
            return None;
        }
        let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
        let mut read_bytes = (buffer.len() * 2) as u32;
        // SAFETY: `buffer` has capacity for `read_bytes` bytes.
        let status = unsafe {
            RegGetValueW(
                self.0,
                None,
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut read_bytes),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let units = (read_bytes as usize / 2).min(buffer.len());
        let end = buffer[..units]
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(units);
        let value = String::from_utf16_lossy(&buffer[..end]);
        (!value.is_empty()).then_some(value)
    }

    pub(crate) fn dword_value(&self, name: PCWSTR) -> Option<u32> {
        let mut value = 0u32;
        let mut bytes = std::mem::size_of::<u32>() as u32;
        // SAFETY: `self.0` is an open key, `name` is NUL-terminated, and
        // `value` holds `bytes` bytes for a `REG_DWORD`.
        let status = unsafe {
            RegGetValueW(
                self.0,
                None,
                name,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut value as *mut u32).cast()),
                Some(&mut bytes),
            )
        };
        (status == ERROR_SUCCESS && bytes == std::mem::size_of::<u32>() as u32).then_some(value)
    }

    /// Reads a `REG_SZ` or unexpanded `REG_EXPAND_SZ` string value, keeping
    /// environment tokens such as `%USERPROFILE%` intact for callers that
    /// expand known-folder tokens themselves.
    pub(crate) fn raw_string_value(&self, name: PCWSTR) -> Option<String> {
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut bytes = 0u32;
        // SAFETY: `self.0` is an open key, `name` is NUL-terminated; passing
        // `None` for `pvData` queries the required byte size.
        let status =
            unsafe { RegGetValueW(self.0, None, name, flags, None, None, Some(&mut bytes)) };
        if status != ERROR_SUCCESS || bytes < 2 {
            return None;
        }
        let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
        let mut read_bytes = (buffer.len() * 2) as u32;
        // SAFETY: `buffer` has capacity for `read_bytes` bytes.
        let status = unsafe {
            RegGetValueW(
                self.0,
                None,
                name,
                flags,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut read_bytes),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let units = (read_bytes as usize / 2).min(buffer.len());
        let end = buffer[..units]
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(units);
        Some(String::from_utf16_lossy(&buffer[..end]))
    }

    pub(crate) fn value_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut buffer = vec![0u16; MAX_PATH as usize + 1];
        let mut index = 0u32;
        loop {
            let mut len = buffer.len() as u32;
            // SAFETY: `self.0` is an open key with `KEY_READ`, `buffer` is a
            // writable UTF-16 buffer of `len` elements.
            let status = unsafe {
                RegEnumValueW(
                    self.0,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status == ERROR_MORE_DATA {
                buffer.resize(buffer.len() * 2, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                break;
            }
            let name = String::from_utf16_lossy(&buffer[..len as usize]);
            if !name.is_empty() {
                names.push(name);
            }
            index += 1;
        }
        names
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened in `RegKey::open` and is closed once.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
