//! Phase 7 native Windows Quick Toggles:
//! - Wi-Fi & Bluetooth (`Windows::Devices::Radios::Radio`)
//! - Active VPN indicator + Windows VPN Settings shortcut
//! - Windows Dark / Light Mode (`HKCU\...\Themes\Personalize` + `WM_SETTINGCHANGE`)
//! - Display Brightness (`Dxva2` DDC/CI `GetMonitorBrightness`/`SetMonitorBrightness` with WMI fallback)

use island_core::BluetoothBatteryDevice;
use serde::{Deserialize, Serialize};

/// Snapshot of system quick toggles displayed in the Toggles tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickTogglesState {
    pub wifi_available: bool,
    pub wifi_enabled: bool,
    pub bluetooth_available: bool,
    pub bluetooth_enabled: bool,
    pub vpn_name: Option<String>,
    pub windows_dark_mode: bool,
    pub brightness_available: bool,
    pub brightness_percent: u8,
    #[serde(default)]
    pub bluetooth_devices: Vec<BluetoothBatteryDevice>,
}

impl Default for QuickTogglesState {
    fn default() -> Self {
        Self {
            wifi_available: false,
            wifi_enabled: false,
            bluetooth_available: false,
            bluetooth_enabled: false,
            vpn_name: None,
            windows_dark_mode: true,
            brightness_available: false,
            brightness_percent: 80,
            bluetooth_devices: Vec::new(),
        }
    }
}

/// Enumerates connected Bluetooth devices reporting a native Windows PnP battery level (`0..=100`).
#[must_use]
pub fn query_bluetooth_batteries() -> Vec<BluetoothBatteryDevice> {
    #[cfg(windows)]
    {
        win32::query_bluetooth_batteries()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Reads current Wi-Fi, Bluetooth, VPN, Dark Mode, and Display Brightness states.
#[must_use]
pub fn query_quick_toggles() -> QuickTogglesState {
    #[cfg(windows)]
    {
        win32::query_all()
    }
    #[cfg(not(windows))]
    {
        QuickTogglesState::default()
    }
}

/// Turns Windows Wi-Fi (`"wifi"`) or Bluetooth (`"bluetooth"`) radio on or off.
pub fn set_radio_state(kind: &str, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::set_radio(kind, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = (kind, enabled);
        Ok(())
    }
}

/// Reads whether Windows Apps currently use Dark Mode (`AppsUseLightTheme == 0`).
#[must_use]
pub fn is_windows_dark_mode() -> bool {
    #[cfg(windows)]
    {
        win32::query_dark_mode()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Switches Windows Apps & System Dark/Light theme and notifies the desktop shell immediately.
pub fn set_windows_dark_mode(dark: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::set_dark_mode(dark)
    }
    #[cfg(not(windows))]
    {
        let _ = dark;
        Ok(())
    }
}

/// Sets display brightness (`0..=100`) via DDC/CI (desktop monitors) or WMI (laptop panels).
pub fn set_display_brightness(percent: u8) -> Result<u8, String> {
    let clamped = percent.min(100);
    #[cfg(windows)]
    {
        win32::set_brightness(clamped)?;
        Ok(clamped)
    }
    #[cfg(not(windows))]
    {
        Ok(clamped)
    }
}

/// Opens Windows Settings → Network & Internet → VPN cleanly.
pub fn open_vpn_settings() -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::shell_open_ms_settings("ms-settings:network-vpn")
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// Immediately locks the Windows workstation via native `LockWorkStation` (zero subprocesses).
pub fn lock_workstation() -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::lock_pc()
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// Puts Windows into standby/sleep mode via native `SetSuspendState` (zero subprocesses).
pub fn sleep_workstation() -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::sleep_pc()
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(windows)]
mod win32 {
    use std::mem::size_of;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use island_core::BluetoothBatteryDevice;
    use windows::Devices::Radios::{Radio, RadioKind, RadioState};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDevicePropertyW,
    };
    use windows::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
    };
    use windows::Win32::Devices::Properties::{
        DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName, DEVPROP_TYPE_BYTE,
        DEVPROP_TYPE_STRING, DEVPROPTYPE,
    };
    use windows::Win32::Foundation::{DEVPROPKEY, ERROR_SUCCESS, HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Power::SetSuspendState;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
        RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_SHOWNORMAL, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };
    use windows::core::{GUID, PCWSTR};

    use super::QuickTogglesState;
    use crate::monitors::active_vpn_name;

    const PERSONALIZE_SUBKEY: &str =
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Paired with `CoInitializeEx` on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    struct RegGuard(HKEY);
    impl Drop for RegGuard {
        fn drop(&mut self) {
            // SAFETY: Paired with `RegOpenKeyExW`.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    struct PhysicalMonitorsGuard(Vec<PHYSICAL_MONITOR>);
    impl Drop for PhysicalMonitorsGuard {
        fn drop(&mut self) {
            if !self.0.is_empty() {
                // SAFETY: `self.0` was populated by `GetPhysicalMonitorsFromHMONITOR`.
                unsafe {
                    let _ = DestroyPhysicalMonitors(&self.0);
                }
            }
        }
    }

    pub fn query_all() -> QuickTogglesState {
        let (wifi_avail, wifi_on, bt_avail, bt_on) = query_radios();
        let vpn_name = active_vpn_name();
        let windows_dark_mode = query_dark_mode();
        let (brightness_available, brightness_percent) = query_brightness();
        let bluetooth_devices = if bt_on {
            query_bluetooth_batteries()
        } else {
            Vec::new()
        };

        QuickTogglesState {
            wifi_available: wifi_avail,
            wifi_enabled: wifi_on,
            bluetooth_available: bt_avail,
            bluetooth_enabled: bt_on,
            vpn_name,
            windows_dark_mode,
            brightness_available,
            brightness_percent,
            bluetooth_devices,
        }
    }

    fn query_radios() -> (bool, bool, bool, bool) {
        // SAFETY: Initialize MTA COM for WinRT `Radio::GetRadiosAsync`.
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let _com = ComGuard(com_ok);

        let Ok(radios) = Radio::GetRadiosAsync().and_then(|op| op.join()) else {
            return (false, false, false, false);
        };

        let mut wifi_avail = false;
        let mut wifi_on = false;
        let mut bt_avail = false;
        let mut bt_on = false;

        for radio in radios {
            let Ok(kind) = radio.Kind() else { continue };
            let is_on = radio.State().is_ok_and(|s| s == RadioState::On);
            if kind == RadioKind::WiFi {
                wifi_avail = true;
                wifi_on |= is_on;
            } else if kind == RadioKind::Bluetooth {
                bt_avail = true;
                bt_on |= is_on;
            }
        }
        (wifi_avail, wifi_on, bt_avail, bt_on)
    }

    pub fn set_radio(kind_str: &str, enabled: bool) -> Result<(), String> {
        let target_kind = match kind_str {
            "wifi" => RadioKind::WiFi,
            "bluetooth" => RadioKind::Bluetooth,
            _ => return Err("unsupported radio kind".into()),
        };

        // SAFETY: Initialize MTA COM for WinRT radio control.
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let _com = ComGuard(com_ok);

        let _ = Radio::RequestAccessAsync().and_then(|op| op.join());
        let radios = Radio::GetRadiosAsync()
            .and_then(|op| op.join())
            .map_err(|e| format!("failed to enumerate Windows radios: {e}"))?;

        let desired = if enabled {
            RadioState::On
        } else {
            RadioState::Off
        };
        let mut matched = false;
        for radio in radios {
            if radio.Kind().ok() == Some(target_kind) {
                matched = true;
                let _ = radio
                    .SetStateAsync(desired)
                    .and_then(|op| op.join())
                    .map_err(|e| format!("failed to toggle {kind_str}: {e}"))?;
            }
        }
        if !matched {
            return Err(format!("No {kind_str} radio hardware detected"));
        }
        Ok(())
    }

    pub fn query_dark_mode() -> bool {
        let wide_sub = to_wide(PERSONALIZE_SUBKEY);
        let wide_val = to_wide("AppsUseLightTheme");
        let mut hkey = HKEY::default();
        // SAFETY: Read-only HKCU registry lookup.
        if unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide_sub.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            )
        }
        .is_err()
        {
            return true;
        }
        let _guard = RegGuard(hkey);

        let mut val: u32 = 0;
        let mut len = size_of::<u32>() as u32;
        let mut rtype = REG_VALUE_TYPE(0);
        // SAFETY: Reading 4-byte REG_DWORD into stack `val`.
        let err = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(wide_val.as_ptr()),
                None,
                Some(&mut rtype),
                Some((&raw mut val).cast::<u8>()),
                Some(&mut len),
            )
        };
        if err == ERROR_SUCCESS { val == 0 } else { true }
    }

    pub fn set_dark_mode(dark: bool) -> Result<(), String> {
        let wide_sub = to_wide(PERSONALIZE_SUBKEY);
        let mut hkey = HKEY::default();
        // SAFETY: Opening HKCU Personalize key with KEY_SET_VALUE.
        unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide_sub.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            )
        }
        .ok()
        .map_err(|e| format!("failed to open Personalize registry key: {e}"))?;
        let _guard = RegGuard(hkey);

        let light_val: u32 = u32::from(!dark);
        let bytes = light_val.to_le_bytes();
        for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
            let wide_name = to_wide(name);
            // SAFETY: Writing 4-byte REG_DWORD value to HKCU Personalize key.
            let err = unsafe {
                RegSetValueExW(
                    hkey,
                    PCWSTR(wide_name.as_ptr()),
                    Some(0),
                    REG_DWORD,
                    Some(&bytes),
                )
            };
            if err != ERROR_SUCCESS {
                return Err(format!("failed to update {name} registry value"));
            }
        }

        // Notify Windows Explorer, taskbar, and apps to switch theme immediately.
        let param = to_wide("ImmersiveColorSet");
        // SAFETY: Broadcasting `WM_SETTINGCHANGE` with null-terminated UTF-16 string and 1s timeout.
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(param.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                1000,
                None,
            );
        }
        Ok(())
    }

    fn query_brightness() -> (bool, u8) {
        if let Some(pct) = query_ddcci_brightness() {
            return (true, pct);
        }
        if let Some(pct) = query_wmi_brightness() {
            return (true, pct);
        }
        (false, 80)
    }

    pub fn set_brightness(percent: u8) -> Result<(), String> {
        if set_ddcci_brightness(percent) {
            return Ok(());
        }
        set_wmi_brightness(percent)
    }

    fn query_ddcci_brightness() -> Option<u8> {
        // SAFETY: Standard Dxva2 monitor handle acquisition paired with RAII `PhysicalMonitorsGuard`.
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut count: u32 = 0;
            GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).ok()?;
            if count == 0 {
                return None;
            }
            let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
            GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).ok()?;
            let guard = PhysicalMonitorsGuard(mons);

            let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
            if GetMonitorBrightness(guard.0[0].hPhysicalMonitor, &mut min, &mut cur, &mut max) != 0
                && max > min
            {
                let pct = ((cur.saturating_sub(min) as f64 / (max - min) as f64) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8;
                return Some(pct);
            }
            None
        }
    }

    fn set_ddcci_brightness(percent: u8) -> bool {
        // SAFETY: Standard Dxva2 DDC/CI brightness update guarded by `PhysicalMonitorsGuard`.
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut count: u32 = 0;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
                return false;
            }
            let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).is_err() {
                return false;
            }
            let guard = PhysicalMonitorsGuard(mons);
            let mut updated = false;
            for mon in &guard.0 {
                let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
                if GetMonitorBrightness(mon.hPhysicalMonitor, &mut min, &mut cur, &mut max) != 0
                    && max > min
                {
                    let target = min + ((u32::from(percent) * (max - min) + 50) / 100);
                    if SetMonitorBrightness(mon.hPhysicalMonitor, target) != 0 {
                        updated = true;
                    }
                }
            }
            updated
        }
    }

    // shortcut: laptop built-in panels expose brightness via WMI (`WmiMonitorBrightness`) rather
    // than DDC/CI; a hidden PowerShell CIM one-liner avoids pulling a heavyweight COM WMI crate.
    // Upgrade to direct IWbemServices only if sub-50ms laptop slider scrubbing is requested.
    fn query_wmi_brightness() -> Option<u8> {
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty CurrentBrightness)",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        text.trim().parse::<u8>().ok().map(|v| v.min(100))
    }

    fn set_wmi_brightness(percent: u8) -> Result<(), String> {
        let script = format!(
            "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1; Invoke-CimMethod -InputObject $m -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={percent}}} | Out-Null"
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("failed to run brightness update: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Monitor does not support DDC/CI or WMI brightness control".into())
        }
    }

    pub fn shell_open_ms_settings(uri: &str) -> Result<(), String> {
        if !uri.starts_with("ms-settings:") {
            return Err("invalid settings URI".into());
        }
        let op = to_wide("open");
        let target = to_wide(uri);
        // SAFETY: `uri` is allowlist-checked to `ms-settings:` and strings are null-terminated UTF-16.
        let code = unsafe {
            ShellExecuteW(
                Some(HWND::default()),
                PCWSTR(op.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (code.0 as isize) > 32 {
            Ok(())
        } else {
            Err("failed to open Windows Settings".into())
        }
    }

    /// Standard Windows PnP Bluetooth Hands-Free & BLE Battery Level property key.
    const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID::from_u128(0x104e_a319_6ee2_4701_bd47_8ddb_f425_bbe5),
        pid: 2,
    };

    struct DevInfoGuard(HDEVINFO);
    impl Drop for DevInfoGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: `self.0` is an owned device-info set handle from `SetupDiGetClassDevsW`.
                unsafe {
                    let _ = SetupDiDestroyDeviceInfoList(self.0);
                }
            }
        }
    }

    pub fn query_bluetooth_batteries() -> Vec<BluetoothBatteryDevice> {
        let mut by_name: std::collections::HashMap<String, u8> = std::collections::HashMap::new();
        for enumerator in ["BTHENUM", "BTHLE"] {
            scan_bt_enumerator(enumerator, &mut by_name);
        }
        let mut out: Vec<BluetoothBatteryDevice> = by_name
            .into_iter()
            .map(|(name, battery_percent)| BluetoothBatteryDevice {
                name,
                battery_percent,
            })
            .collect();
        out.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });
        out.truncate(8);
        out
    }

    fn scan_bt_enumerator(enumerator: &str, out: &mut std::collections::HashMap<String, u8>) {
        let enum_w = to_wide(enumerator);
        // SAFETY: Querying present PnP Bluetooth devices; `DevInfoGuard` ensures cleanup.
        let Ok(dev_info) = (unsafe {
            SetupDiGetClassDevsW(
                None,
                PCWSTR(enum_w.as_ptr()),
                None,
                DIGCF_ALLCLASSES | DIGCF_PRESENT,
            )
        }) else {
            return;
        };
        if dev_info.is_invalid() {
            return;
        }
        let _guard = DevInfoGuard(dev_info);

        let mut index = 0u32;
        loop {
            let mut dev_data = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            // SAFETY: Enumerating PnP device info entries inside valid `dev_info` set.
            if unsafe { SetupDiEnumDeviceInfo(dev_info, index, &raw mut dev_data) }.is_err() {
                break;
            }
            index = index.saturating_add(1);

            if let Some(pct) = read_device_battery_byte(dev_info, &dev_data) {
                let raw_name =
                    read_device_string_prop(dev_info, &dev_data, &DEVPKEY_Device_FriendlyName)
                        .or_else(|| {
                            read_device_string_prop(dev_info, &dev_data, &DEVPKEY_Device_DeviceDesc)
                        })
                        .unwrap_or_else(|| "Bluetooth Device".into());
                let clean = super::clean_bt_device_name(&raw_name);
                if !clean.is_empty() {
                    out.insert(clean, pct);
                }
            }
        }
    }

    fn read_device_battery_byte(dev_info: HDEVINFO, dev_data: &SP_DEVINFO_DATA) -> Option<u8> {
        let mut prop_type = DEVPROPTYPE::default();
        let mut buf = [0u8; 4];
        let mut required = 0u32;
        // SAFETY: Reading fixed 1-byte `DEVPKEY_BLUETOOTH_BATTERY` property into stack buffer.
        let ok = unsafe {
            SetupDiGetDevicePropertyW(
                dev_info,
                dev_data,
                &DEVPKEY_BLUETOOTH_BATTERY,
                &raw mut prop_type,
                Some(&mut buf),
                Some(&raw mut required),
                0,
            )
        }
        .is_ok();
        if ok && prop_type == DEVPROP_TYPE_BYTE && required >= 1 && buf[0] <= 100 {
            Some(buf[0])
        } else {
            None
        }
    }

    fn read_device_string_prop(
        dev_info: HDEVINFO,
        dev_data: &SP_DEVINFO_DATA,
        key: &DEVPROPKEY,
    ) -> Option<String> {
        let mut prop_type = DEVPROPTYPE::default();
        let mut buf = [0u8; 512];
        let mut required = 0u32;
        // SAFETY: Reading UTF-16LE PnP string property into bounded stack buffer.
        let ok = unsafe {
            SetupDiGetDevicePropertyW(
                dev_info,
                dev_data,
                key,
                &raw mut prop_type,
                Some(&mut buf),
                Some(&raw mut required),
                0,
            )
        }
        .is_ok();
        if !ok || prop_type != DEVPROP_TYPE_STRING || required < 2 {
            return None;
        }
        let byte_len = (required as usize).min(buf.len());
        let units: Vec<u16> = buf[..byte_len]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let s = String::from_utf16_lossy(&units).trim().to_owned();
        if s.is_empty() { None } else { Some(s) }
    }

    pub fn lock_pc() -> Result<(), String> {
        // SAFETY: `LockWorkStation` is a side-effect-only Win32 shell command locking the active session.
        unsafe { LockWorkStation() }.map_err(|e| format!("failed to lock workstation: {e}"))
    }

    pub fn sleep_pc() -> Result<(), String> {
        // SAFETY: `SetSuspendState(0, 0, 0)` (Win32 `BOOLEAN` = `u8`) requests standard S3/Modern
        // Standby sleep without forcing open apps to abort or disabling wakeup events.
        if unsafe { SetSuspendState(0, 0, 0) } != 0 {
            Ok(())
        } else {
            Err("Windows declined sleep request".into())
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn clean_bt_device_name(raw: &str) -> String {
    let mut name = raw.trim();
    for suffix in [
        " Hands-Free AG Audio",
        " Hands-Free HF Audio",
        " Hands-Free",
        " Stereo",
        " Avrcp Transport",
        " Audio",
        " Battery Service",
    ] {
        if let Some(stripped) = name.strip_suffix(suffix)
            && !stripped.trim().is_empty()
        {
            name = stripped.trim();
        }
    }
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::clean_bt_device_name;

    #[test]
    fn strips_noisy_windows_bluetooth_profile_suffixes() {
        assert_eq!(
            clean_bt_device_name("WH-1000XM5 Hands-Free AG Audio"),
            "WH-1000XM5"
        );
        assert_eq!(
            clean_bt_device_name("AirPods Pro Hands-Free"),
            "AirPods Pro"
        );
        assert_eq!(clean_bt_device_name("MX Master 3S"), "MX Master 3S");
    }
}
