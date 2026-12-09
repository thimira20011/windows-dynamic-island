//! Windows Core Audio (WASAPI) master volume, mute toggle, and audio output device switcher.
//!
//! Runs on a dedicated MTA COM thread that sleeps cleanly when idle and refreshes immediately
//! upon UI expand or command dispatch to keep background CPU usage near 0%.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use island_core::AudioState;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::state::RuntimeFlags;

pub type SharedAudioState = Arc<Mutex<AudioState>>;

/// Commands sent from Tauri IPC to the WASAPI worker thread.
#[derive(Debug, Clone)]
pub enum AudioCommand {
    Refresh,
    SetVolume(u8),
    ToggleMute,
    SetDefaultDevice(String),
}

/// Handle owned by Tauri state to inspect and control system audio.
#[derive(Debug, Clone)]
pub struct AudioBridge {
    pub state: SharedAudioState,
    tx: Sender<AudioCommand>,
}

impl AudioBridge {
    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.tx.send(cmd);
    }

    #[must_use]
    pub fn snapshot(&self) -> AudioState {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

pub fn spawn_audio_worker(
    app: AppHandle,
    flags: Arc<RuntimeFlags>,
    cancel: CancellationToken,
) -> AudioBridge {
    let state = Arc::new(Mutex::new(AudioState::default()));
    let (tx, rx) = mpsc::channel::<AudioCommand>();

    #[cfg(windows)]
    win32::spawn(app, Arc::clone(&state), flags, rx, cancel);

    #[cfg(not(windows))]
    {
        let _ = (app, flags, rx, cancel);
    }

    AudioBridge { state, tx }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::{Duration, Instant};

    use island_core::{AudioDevice, AudioState};
    use tauri::{AppHandle, Emitter};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDeviceEnumerator, MMDeviceEnumerator,
        eCommunications, eConsole, eMultimedia, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize, STGM_READ,
    };
    use windows::core::{GUID, HRESULT, Interface, PCWSTR, PWSTR};

    use super::{AudioCommand, SharedAudioState};
    use crate::state::RuntimeFlags;

    // shortcut: uses Windows undocumented `CPolicyConfigClient` COM interface for default audio
    // output switching (standard approach used by EarTrumpet/SoundSwitch); upgrade if Microsoft
    // publishes an official public WinRT API for default render endpoint switching.
    const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870a_f99c_171d_4f9e_af0d_e63d_f40c_2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf867_9f50_850a_41cf_9c72_430f_2902_90c8);

    #[repr(C)]
    struct IPolicyConfigVtbl {
        // IUnknown (3 methods)
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        // IPolicyConfig slots 3..=12 (unused)
        _unused: [*const c_void; 10],
        // Slot 13: HRESULT SetDefaultEndpoint(PCWSTR wszDeviceId, ERole role)
        set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
    }

    struct ComGuard(bool);

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Paired with `CoInitializeEx` on this worker thread.
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct CoTaskMemStr(PWSTR);

    impl Drop for CoTaskMemStr {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` was allocated by COM (`CoTaskMemAlloc`) via `GetId` / `PropVariantToStringAlloc`.
                unsafe {
                    CoTaskMemFree(Some(self.0.0.cast::<c_void>()));
                }
            }
        }
    }

    pub fn spawn(
        app: AppHandle,
        shared: SharedAudioState,
        flags: Arc<RuntimeFlags>,
        rx: Receiver<AudioCommand>,
        cancel: CancellationToken,
    ) {
        let res = std::thread::Builder::new()
            .name("island-wasapi-audio".into())
            .spawn(move || {
                run_worker(&app, &shared, &flags, &rx, &cancel);
            });

        if let Err(err) = res {
            tracing::error!(error = %err, "failed to spawn wasapi audio worker");
        }
    }

    fn run_worker(
        app: &AppHandle,
        shared: &SharedAudioState,
        flags: &RuntimeFlags,
        rx: &Receiver<AudioCommand>,
        cancel: &CancellationToken,
    ) {
        // SAFETY: Dedicated MTA COM thread for WASAPI device enumeration, volume control, and peak metering.
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let _com_guard = ComGuard(com_ok);

        // SAFETY: Creating standard in-process WASAPI `MMDeviceEnumerator`.
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
        else {
            tracing::warn!("unable to initialize WASAPI MMDeviceEnumerator");
            return;
        };

        // Initial snapshot on startup.
        publish_if_changed(app, shared, read_audio_state(&enumerator, true, &[]));
        let mut last_state_poll = Instant::now();
        let mut last_device_enum = Instant::now();
        let mut cached_meter: Option<IAudioMeterInformation> = activate_peak_meter(&enumerator);
        let mut last_peak_emitted: f32 = 0.0;

        while !cancel.is_cancelled() {
            let meter_active = flags.is_wave_meter_needed();
            let wait = if meter_active {
                Duration::from_millis(55)
            } else {
                Duration::from_millis(3000)
            };

            match rx.recv_timeout(wait) {
                Ok(cmd) => {
                    let mut device_changed = false;
                    let mut enum_devices = false;
                    match cmd {
                        AudioCommand::Refresh => {
                            enum_devices = true;
                        }
                        AudioCommand::SetVolume(pct) => {
                            let _ = set_master_volume(&enumerator, pct);
                        }
                        AudioCommand::ToggleMute => {
                            let _ = toggle_mute(&enumerator);
                        }
                        AudioCommand::SetDefaultDevice(id) => {
                            let is_known_device = shared
                                .lock()
                                .map(|g| g.devices.iter().any(|d| d.id == id))
                                .unwrap_or(false);
                            if !is_known_device {
                                tracing::warn!(
                                    "ignored unknown audio output device switch request"
                                );
                            } else if let Err(err) = set_default_audio_endpoint(&id) {
                                tracing::warn!(error = %err, "failed to switch default audio output");
                            } else {
                                device_changed = true;
                                enum_devices = true;
                            }
                        }
                    }
                    let cached_devs = shared.lock().map(|g| g.devices.clone()).unwrap_or_default();
                    publish_if_changed(
                        app,
                        shared,
                        read_audio_state(&enumerator, enum_devices, &cached_devs),
                    );
                    last_state_poll = Instant::now();
                    if enum_devices {
                        last_device_enum = Instant::now();
                    }
                    if device_changed {
                        cached_meter = activate_peak_meter(&enumerator);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if last_state_poll.elapsed() >= Duration::from_millis(3000) {
                        if !flags.is_hidden() {
                            let (prev_id, cached_devs) = shared
                                .lock()
                                .map(|g| (g.default_device_id.clone(), g.devices.clone()))
                                .unwrap_or((None, Vec::new()));
                            let need_enum = last_device_enum.elapsed() >= Duration::from_secs(12);
                            let next_state = read_audio_state(&enumerator, need_enum, &cached_devs);
                            let changed_dev = prev_id != next_state.default_device_id;
                            let final_state = if changed_dev && !need_enum {
                                last_device_enum = Instant::now();
                                read_audio_state(&enumerator, true, &cached_devs)
                            } else {
                                if need_enum {
                                    last_device_enum = Instant::now();
                                }
                                next_state
                            };
                            publish_if_changed(app, shared, final_state);
                            if changed_dev || cached_meter.is_none() {
                                cached_meter = activate_peak_meter(&enumerator);
                            }
                        }
                        last_state_poll = Instant::now();
                    }

                    if meter_active {
                        if let Some(meter) = cached_meter.as_ref() {
                            // SAFETY: `meter` is a live `IAudioMeterInformation` COM interface on this MTA thread.
                            match unsafe { meter.GetPeakValue() } {
                                Ok(raw) => {
                                    let peak = raw.clamp(0.0, 1.0);
                                    if (peak - last_peak_emitted).abs() >= 0.015 {
                                        last_peak_emitted = peak;
                                        let _ = app.emit("island://audio-peak", peak);
                                    }
                                }
                                Err(_) => {
                                    cached_meter = activate_peak_meter(&enumerator);
                                }
                            }
                        }
                    } else if last_peak_emitted > 0.0 {
                        last_peak_emitted = 0.0;
                        let _ = app.emit("island://audio-peak", 0.0_f32);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn activate_peak_meter(enumerator: &IMMDeviceEnumerator) -> Option<IAudioMeterInformation> {
        // SAFETY: Activating standard `IAudioMeterInformation` on default render endpoint.
        unsafe {
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            dev.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
                .ok()
        }
    }

    fn publish_if_changed(app: &AppHandle, shared: &SharedAudioState, next: AudioState) {
        let changed = if let Ok(mut guard) = shared.lock() {
            if *guard != next {
                *guard = next.clone();
                true
            } else {
                false
            }
        } else {
            false
        };

        if changed {
            let _ = app.emit("island://audio-update", next);
        }
    }

    fn read_audio_state(
        enumerator: &IMMDeviceEnumerator,
        enum_devices: bool,
        cached_devices: &[AudioDevice],
    ) -> AudioState {
        let mut state = AudioState::default();

        // SAFETY: `enumerator` is a valid COM object on this MTA thread.
        let default_dev_opt = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok();
        if let Some(default_dev) = default_dev_opt {
            // SAFETY: `default_dev` is a live `IMMDevice` acquired on this MTA thread.
            let raw_id_opt = unsafe { default_dev.GetId() }.ok();
            if let Some(raw_id) = raw_id_opt {
                let id_guard = CoTaskMemStr(raw_id);
                // SAFETY: `id_guard.0` is a valid null-terminated UTF-16 string from `GetId`.
                let id_str = unsafe { id_guard.0.to_string() }.unwrap_or_default();
                state.default_device_id = Some(id_str);
            }
            if let Some(name) = read_friendly_name(&default_dev) {
                state.default_device_name = shorten_device_name(&name);
            }
            // SAFETY: Activating standard `IAudioEndpointVolume` on a valid `IMMDevice`.
            let ep_vol_opt =
                unsafe { default_dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.ok();
            if let Some(ep_vol) = ep_vol_opt {
                // SAFETY: `ep_vol` is a valid `IAudioEndpointVolume` on this MTA thread.
                let scalar_opt = unsafe { ep_vol.GetMasterVolumeLevelScalar() }.ok();
                if let Some(scalar) = scalar_opt {
                    state.volume_percent = (scalar.clamp(0.0, 1.0) * 100.0).round() as u8;
                }
                // SAFETY: `ep_vol` is a valid `IAudioEndpointVolume` on this MTA thread.
                let muted_opt = unsafe { ep_vol.GetMute() }.ok();
                if let Some(muted) = muted_opt {
                    state.muted = muted.as_bool();
                }
            }
        }

        if !enum_devices && !cached_devices.is_empty() {
            state.devices = cached_devices
                .iter()
                .map(|d| AudioDevice {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    is_default: state.default_device_id.as_deref() == Some(d.id.as_str()),
                })
                .collect();
        } else {
            // SAFETY: `EnumAudioEndpoints` returns active render devices on this MTA thread.
            let collection_opt =
                unsafe { enumerator.EnumAudioEndpoints(EDataFlow(eRender.0), DEVICE_STATE_ACTIVE) }
                    .ok();
            if let Some(collection) = collection_opt {
                // SAFETY: `collection` is a valid `IMMDeviceCollection` on this MTA thread.
                let count = unsafe { collection.GetCount() }.unwrap_or(0);
                state.devices.reserve(count as usize);
                for i in 0..count {
                    // SAFETY: `i < count` bounds-checked against `collection.GetCount()`.
                    let Ok(dev) = (unsafe { collection.Item(i) }) else {
                        continue;
                    };
                    // SAFETY: `dev` is a valid `IMMDevice` from `collection.Item(i)`.
                    let Ok(raw_id) = (unsafe { dev.GetId() }) else {
                        continue;
                    };
                    let id_guard = CoTaskMemStr(raw_id);
                    // SAFETY: `id_guard.0` is null-terminated UTF-16 from `IMMDevice::GetId`.
                    let id = unsafe { id_guard.0.to_string() }.unwrap_or_default();
                    let full_name =
                        read_friendly_name(&dev).unwrap_or_else(|| "Audio Output".into());
                    let is_default = state.default_device_id.as_deref() == Some(id.as_str());
                    state.devices.push(AudioDevice {
                        id,
                        name: shorten_device_name(&full_name),
                        is_default,
                    });
                }
            }
        }

        if state.default_device_name.is_empty() {
            state.default_device_name = "Speakers".into();
        }
        state
    }

    fn read_friendly_name(dev: &windows::Win32::Media::Audio::IMMDevice) -> Option<String> {
        // SAFETY: Opening read-only property store on valid `IMMDevice`.
        let store = unsafe { dev.OpenPropertyStore(STGM_READ) }.ok()?;
        // SAFETY: Querying standard `PKEY_Device_FriendlyName` from live `IPropertyStore`.
        let prop = unsafe { store.GetValue(&PKEY_Device_FriendlyName) }.ok()?;
        // SAFETY: Converting a valid `PROPVARIANT` to a COM-allocated UTF-16 string.
        let raw_pwstr = unsafe { PropVariantToStringAlloc(&prop) }.ok()?;
        let guard = CoTaskMemStr(raw_pwstr);
        // SAFETY: `guard.0` is null-terminated UTF-16 allocated by `PropVariantToStringAlloc`.
        unsafe { guard.0.to_string() }.ok()
    }

    fn shorten_device_name(name: &str) -> String {
        // e.g. "Speakers (Realtek(R) Audio)" -> keep concise readable label
        let trimmed = name.trim();
        if let Some((prefix, _)) = trimmed.split_once(" (")
            && prefix.len() >= 3
            && trimmed.len() > 24
        {
            return prefix.trim().to_owned();
        }
        trimmed.to_owned()
    }

    fn set_master_volume(enumerator: &IMMDeviceEnumerator, pct: u8) -> windows::core::Result<()> {
        // SAFETY: `enumerator` and activated `IAudioEndpointVolume` live on this MTA thread.
        unsafe {
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let ep_vol = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
            let scalar = f32::from(pct.min(100)) / 100.0;
            ep_vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null())?;
            if pct > 0 {
                let _ = ep_vol.SetMute(false, std::ptr::null());
            }
        }
        Ok(())
    }

    fn toggle_mute(enumerator: &IMMDeviceEnumerator) -> windows::core::Result<()> {
        // SAFETY: `enumerator` and activated `IAudioEndpointVolume` live on this MTA thread.
        unsafe {
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let ep_vol = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
            let cur = ep_vol.GetMute()?.as_bool();
            ep_vol.SetMute(!cur, std::ptr::null())?;
        }
        Ok(())
    }

    fn set_default_audio_endpoint(device_id: &str) -> Result<(), String> {
        let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();

        // SAFETY: Creating standard `CPolicyConfigClient` and querying `IID_POLICY_CONFIG` on this MTA thread.
        let unk: windows::core::IUnknown =
            unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) }
                .map_err(|e| format!("CoCreateInstance CPolicyConfigClient failed: {e}"))?;

        let mut raw_policy: *mut c_void = std::ptr::null_mut();
        // SAFETY: Valid COM `QueryInterface` call writing into `raw_policy`.
        let qi_hr = unsafe { unk.query(&IID_POLICY_CONFIG, &mut raw_policy) };
        if qi_hr.is_err() || raw_policy.is_null() {
            return Err(format!("QueryInterface IPolicyConfig failed: {qi_hr:?}"));
        }

        // SAFETY: `raw_policy` is a valid non-null `IPolicyConfig` COM pointer whose first field
        // is a pointer to `IPolicyConfigVtbl`. We invoke `SetDefaultEndpoint` and always `Release`.
        let result = unsafe {
            let vtbl = *(raw_policy as *const *const IPolicyConfigVtbl);
            let mut last_hr = HRESULT(0);
            for role in [eConsole, eMultimedia, eCommunications] {
                last_hr = ((*vtbl).set_default_endpoint)(raw_policy, PCWSTR(wide.as_ptr()), role);
            }
            ((*vtbl).release)(raw_policy);
            last_hr
        };

        if result.is_err() {
            Err(format!("SetDefaultEndpoint failed: {result:?}"))
        } else {
            Ok(())
        }
    }
}
