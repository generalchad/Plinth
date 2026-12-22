//! Display monitor enumeration with stable identifiers (ROADMAP F-19, D38).
//!
//! Queries `QueryDisplayConfig` for EDID manufacturer/product codes, device
//! path, and friendly monitor names, then correlates active paths with
//! `EnumDisplayMonitors` / `MONITORINFOEXW` and `GetDpiForMonitor`. Falls back
//! to the GDI device name (`\\.\DISPLAYn`) or geometry when display-config
//! metadata is unavailable.

use std::collections::HashMap;

use plinth_core::geometry::Rect;
use plinth_core::{MonitorId, MonitorInfo};
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

/// One display summary row, as the debug window's legacy readout uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRow {
    pub rect: Rect,
    /// The rect less the taskbar and docked toolbars.
    pub work: Rect,
    pub dpi: u32,
    pub primary: bool,
}

/// Every connected display with stable id, friendly name, bounds, work area,
/// effective DPI, and primary flag (ROADMAP F-19, D38).
/// https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumdisplaymonitors
pub fn monitor_infos() -> Vec<MonitorInfo> {
    let config_map = query_display_config_map();
    let mut raw: Vec<(String, Rect, Rect, u32, bool)> = Vec::new();

    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut unused) = (0, 0);
        // SAFETY: `monitor` is live during the callback, `info` is sized for
        // the call, and `list` points to `raw` for the duration of enumeration.
        unsafe {
            if !GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() {
                return BOOL::from(true);
            }
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
            let device_name = utf16_z_to_string(&info.szDevice);
            (*(list.0 as *mut Vec<(String, Rect, Rect, u32, bool)>)).push((
                device_name,
                rect_of(info.monitorInfo.rcMonitor),
                rect_of(info.monitorInfo.rcWork),
                if dpi == 0 { 96 } else { dpi },
                info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            ));
        }
        BOOL::from(true)
    }

    // SAFETY: the callback only pushes into `raw`, which outlives the call.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut raw as *mut Vec<(String, Rect, Rect, u32, bool)> as isize),
        );
    }

    raw.into_iter()
        .map(|(device_name, rect, work, dpi, primary)| {
            let key = device_name.to_ascii_uppercase();
            let (id, name) = config_map
                .get(&key)
                .cloned()
                .unwrap_or_else(|| (fallback_monitor_id(&device_name, rect), String::new()));
            MonitorInfo {
                id,
                name,
                device_name,
                rect,
                work,
                dpi,
                primary,
            }
        })
        .collect()
}

/// Every display, in the order Windows enumerates them.
pub fn monitors() -> Vec<MonitorRow> {
    monitor_infos()
        .into_iter()
        .map(|info| MonitorRow {
            rect: info.rect,
            work: info.work,
            dpi: info.dpi,
            primary: info.primary,
        })
        .collect()
}

/// Maps uppercased GDI device name (`\\.\DISPLAY1`) to `(MonitorId, friendly name)`.
fn query_display_config_map() -> HashMap<String, (MonitorId, String)> {
    let mut map = HashMap::new();
    let Some(paths) = query_active_paths() else {
        return map;
    };
    for path in paths {
        let mut source_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        source_name.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
        source_name.header.adapterId = path.sourceInfo.adapterId;
        source_name.header.id = path.sourceInfo.id;

        // SAFETY: header type, size, adapterId, and id match the struct.
        let source_ok = unsafe { DisplayConfigGetDeviceInfo(&mut source_name.header) }
            == ERROR_SUCCESS.0 as i32;
        if !source_ok {
            continue;
        }
        let gdi_name = utf16_z_to_string(&source_name.viewGdiDeviceName);
        if gdi_name.is_empty() {
            continue;
        }

        let mut target_name = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        target_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        target_name.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
        target_name.header.adapterId = path.targetInfo.adapterId;
        target_name.header.id = path.targetInfo.id;

        // SAFETY: header type, size, adapterId, and id match the struct.
        let target_ok = unsafe { DisplayConfigGetDeviceInfo(&mut target_name.header) }
            == ERROR_SUCCESS.0 as i32;
        if !target_ok {
            continue;
        }
        let friendly = utf16_z_to_string(&target_name.monitorFriendlyDeviceName);
        let device_path = utf16_z_to_string(&target_name.monitorDevicePath);
        let id = edid_monitor_id(
            target_name.edidManufactureId,
            target_name.edidProductCodeId,
            &device_path,
            path.targetInfo.id,
        );
        map.insert(gdi_name.to_ascii_uppercase(), (id, friendly));
    }
    map
}

fn query_active_paths() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    // Retry once if the active display topology changed between size and query.
    for _ in 0..2 {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        // SAFETY: output counts are valid stack locals.
        let sized = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if sized != ERROR_SUCCESS {
            return None;
        }
        if path_count == 0 {
            return Some(Vec::new());
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: buffers are allocated to the lengths returned above.
        let queried = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if queried == ERROR_SUCCESS {
            paths.truncate(path_count as usize);
            return Some(paths);
        }
        if queried != ERROR_INSUFFICIENT_BUFFER {
            return None;
        }
    }
    None
}

/// Builds a stable monitor identifier from EDID metadata, device path, or
/// target id.
fn edid_monitor_id(mfg: u16, prod: u16, device_path: &str, target_id: u32) -> MonitorId {
    let trimmed = device_path.trim();
    if mfg != 0 || prod != 0 {
        if trimmed.is_empty() {
            MonitorId::new(format!("edid:{mfg:04x}:{prod:04x}:{target_id:08x}"))
        } else {
            let hash = fnv1a64(trimmed.to_ascii_lowercase().as_bytes());
            MonitorId::new(format!("edid:{mfg:04x}:{prod:04x}:{hash:016x}"))
        }
    } else if !trimmed.is_empty() {
        let hash = fnv1a64(trimmed.to_ascii_lowercase().as_bytes());
        MonitorId::new(format!("path:{hash:016x}"))
    } else {
        MonitorId::new(format!("target:{target_id:08x}"))
    }
}

/// Fallback identifier when `QueryDisplayConfig` has no entry for a monitor.
fn fallback_monitor_id(device_name: &str, rect: Rect) -> MonitorId {
    let trimmed = device_name.trim();
    if !trimmed.is_empty() {
        MonitorId::new(format!("dev:{}", trimmed.to_ascii_uppercase()))
    } else {
        MonitorId::new(format!(
            "rect:{},{},{},{}",
            rect.x, rect.y, rect.width, rect.height
        ))
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn rect_of(rect: RECT) -> Rect {
    Rect::new(
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edid_monitor_id_is_deterministic_and_distinguishes_ports() {
        let p1 = r"\\?\DISPLAY#DEL41C6#5&1234&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        let p2 = r"\\?\DISPLAY#DEL41C6#5&1234&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        let a = edid_monitor_id(0x10ac, 0x41c6, p1, 4352);
        let a_upper = edid_monitor_id(0x10ac, 0x41c6, &p1.to_ascii_uppercase(), 4352);
        let b = edid_monitor_id(0x10ac, 0x41c6, p2, 4353);
        assert_eq!(a, a_upper);
        assert_ne!(a, b);
        assert!(a.as_str().starts_with("edid:10ac:41c6:"));

        let no_path = edid_monitor_id(0x10ac, 0x41c6, "", 9);
        assert_eq!(no_path, MonitorId::new("edid:10ac:41c6:00000009"));
        assert!(edid_monitor_id(0, 0, p1, 1).as_str().starts_with("path:"));
        assert_eq!(
            edid_monitor_id(0, 0, "", 0x2a),
            MonitorId::new("target:0000002a")
        );
    }

    #[test]
    fn fallback_monitor_id_prefers_device_name_then_geometry() {
        let r = Rect::new(0, 0, 1920, 1080);
        assert_eq!(
            fallback_monitor_id(r"\\.\display1", r),
            MonitorId::new(r"dev:\\.\DISPLAY1")
        );
        assert_eq!(
            fallback_monitor_id("  ", r),
            MonitorId::new("rect:0,0,1920,1080")
        );
    }

    #[test]
    fn there_is_one_primary_monitor_with_non_empty_id() {
        let infos = monitor_infos();
        assert!(!infos.is_empty());
        assert_eq!(infos.iter().filter(|m| m.primary).count(), 1);
        assert!(infos.iter().all(|m| !m.id.is_empty()));
        assert!(infos.iter().all(|m| m.dpi >= 96 && m.rect.width > 0));
    }
}
