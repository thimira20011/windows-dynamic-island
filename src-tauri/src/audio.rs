//! Windows Core Audio (WASAPI) master volume, mute toggle, and audio output device switcher.
//!
//! Runs on a dedicated MTA COM thread that sleeps cleanly when idle and refreshes immediately
//! upon UI expand or command dispatch to keep background CPU usage near 0%.

use std::sync::mpsc::{self, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use island_core::{AppAudioSession, AudioState};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::state::RuntimeFlags;

pub type SharedAudioState = Arc<Mutex<AudioState>>;

/// Commands sent from Tauri IPC or native WASAPI callbacks to the audio worker thread.
#[derive(Debug, Clone)]
pub enum AudioCommand {
    Refresh,
    SetVolume(u8),
    AdjustVolume(i8),
    ToggleMute,
    ToggleMicMute,
    ToggleMicMuteWithHud,
    SetDefaultDevice(String),
    CycleDefaultDeviceWithHud,
    ExternalVolumeChanged {
        volume_percent: u8,
        muted: bool,
    },
    ListAppSessions(SyncSender<Vec<AppAudioSession>>),
    SetAppSessionVolume {
        pid: u32,
        volume_percent: u8,
        reply: SyncSender<Vec<AppAudioSession>>,
    },
    ToggleAppSessionMute {
        pid: u32,
        reply: SyncSender<Vec<AppAudioSession>>,
    },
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

    /// Queries active per-application WASAPI render sessions on the existing MTA COM worker.
    #[must_use]
    pub fn list_app_sessions(&self) -> Vec<AppAudioSession> {
        let (reply, rx) = mpsc::sync_channel(1);
        if self.tx.send(AudioCommand::ListAppSessions(reply)).is_err() {
            return Vec::new();
        }
        rx.recv_timeout(Duration::from_millis(600))
            .unwrap_or_default()
    }

    /// Adjusts an individual app session's WASAPI volume (`0..=100`) and returns updated sessions.
    #[must_use]
    pub fn set_app_session_volume(&self, pid: u32, volume_percent: u8) -> Vec<AppAudioSession> {
        let (reply, rx) = mpsc::sync_channel(1);
        let cmd = AudioCommand::SetAppSessionVolume {
            pid,
            volume_percent: volume_percent.min(100),
            reply,
        };
        if self.tx.send(cmd).is_err() {
            return Vec::new();
        }
        rx.recv_timeout(Duration::from_millis(600))
            .unwrap_or_default()
    }

    /// Toggles mute on an individual app audio session and returns updated sessions.
    #[must_use]
    pub fn toggle_app_session_mute(&self, pid: u32) -> Vec<AppAudioSession> {
        let (reply, rx) = mpsc::sync_channel(1);
        if self
            .tx
            .send(AudioCommand::ToggleAppSessionMute { pid, reply })
            .is_err()
        {
            return Vec::new();
        }
        rx.recv_timeout(Duration::from_millis(600))
            .unwrap_or_default()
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
    win32::spawn(app, Arc::clone(&state), flags, tx.clone(), rx, cancel);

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
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
    use std::time::{Duration, Instant};

    use island_core::{
        AppAudioSession, AudioDevice, AudioState, StatusHudEvent, VolumeHudEvent,
        pick_next_audio_device_index,
    };
    use tauri::{AppHandle, Emitter};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Media::Audio::Endpoints::{
        IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
        IAudioMeterInformation,
    };
    use windows::Win32::Media::Audio::{
        AUDIO_VOLUME_NOTIFICATION_DATA, AudioSessionStateActive, AudioSessionStateExpired,
        DEVICE_STATE_ACTIVE, EDataFlow, ERole, IAudioSessionControl2, IAudioSessionManager2,
        IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eCapture, eCommunications,
        eConsole, eMultimedia, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize, STGM_READ,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::{GUID, HRESULT, Interface, PCWSTR, PWSTR, implement};

    use super::{AudioCommand, SharedAudioState};
    use crate::state::RuntimeFlags;

    /// Custom event-context GUID passed when *our own* Home slider updates volume, so the WASAPI
    /// `OnNotify` callback ignores self-originated slider drags and only flashes the compact HUD
    /// for hardware volume keys, headsets, and external apps.
    const ISLAND_AUDIO_CTX_GUID: GUID = GUID::from_u128(0x9a4b_8c21_51f0_4d7a_8e61_2026_1209_2130);

    #[implement(IAudioEndpointVolumeCallback)]
    struct VolumeChangeCallback {
        tx: Sender<AudioCommand>,
    }

    impl IAudioEndpointVolumeCallback_Impl for VolumeChangeCallback_Impl {
        fn OnNotify(
            &self,
            pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA,
        ) -> windows::core::Result<()> {
            if pnotify.is_null() {
                return Ok(());
            }
            // SAFETY: Windows Audio Engine passes a valid `AUDIO_VOLUME_NOTIFICATION_DATA` pointer
            // for the synchronous duration of `OnNotify`.
            let data = unsafe { &*pnotify };
            if data.guidEventContext == ISLAND_AUDIO_CTX_GUID {
                return Ok(());
            }
            let volume_percent = (data.fMasterVolume.clamp(0.0, 1.0) * 100.0).round() as u8;
            let muted = data.bMuted.as_bool();
            let _ = self.tx.send(AudioCommand::ExternalVolumeChanged {
                volume_percent,
                muted,
            });
            Ok(())
        }
    }

    struct VolumeNotifyGuard {
        endpoint: IAudioEndpointVolume,
        callback: IAudioEndpointVolumeCallback,
    }

    impl Drop for VolumeNotifyGuard {
        fn drop(&mut self) {
            // SAFETY: Paired with a successful `RegisterControlChangeNotify` on `self.endpoint`.
            unsafe {
                let _ = self.endpoint.UnregisterControlChangeNotify(&self.callback);
            }
        }
    }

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
        tx: Sender<AudioCommand>,
        rx: Receiver<AudioCommand>,
        cancel: CancellationToken,
    ) {
        let res = std::thread::Builder::new()
            .name("island-wasapi-audio".into())
            .spawn(move || {
                run_worker(&app, &shared, &flags, &tx, &rx, &cancel);
            });

        if let Err(err) = res {
            tracing::error!(error = %err, "failed to spawn wasapi audio worker");
        }
    }

    fn attach_volume_callback(
        enumerator: &IMMDeviceEnumerator,
        tx: &Sender<AudioCommand>,
    ) -> Option<VolumeNotifyGuard> {
        // SAFETY: Activating default render endpoint and registering COM callback on this MTA thread.
        unsafe {
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let endpoint = dev
                .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                .ok()?;
            let callback: IAudioEndpointVolumeCallback =
                VolumeChangeCallback { tx: tx.clone() }.into();
            endpoint.RegisterControlChangeNotify(&callback).ok()?;
            Some(VolumeNotifyGuard { endpoint, callback })
        }
    }

    fn run_worker(
        app: &AppHandle,
        shared: &SharedAudioState,
        flags: &RuntimeFlags,
        tx: &Sender<AudioCommand>,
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
        let mut _vol_notify_guard: Option<VolumeNotifyGuard> =
            attach_volume_callback(&enumerator, tx);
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
                    let mut emit_hud: Option<VolumeHudEvent> = None;

                    match cmd {
                        AudioCommand::Refresh => {
                            enum_devices = true;
                        }
                        AudioCommand::SetVolume(pct) => {
                            let _ = set_master_volume(&enumerator, pct);
                        }
                        AudioCommand::AdjustVolume(delta) => {
                            let cur = shared.lock().map(|g| g.volume_percent).unwrap_or(50);
                            let next = (i16::from(cur) + i16::from(delta)).clamp(0, 100) as u8;
                            let _ = set_master_volume(&enumerator, next);
                            emit_hud = Some(VolumeHudEvent {
                                volume_percent: next,
                                muted: next == 0,
                            });
                        }
                        AudioCommand::ToggleMute => {
                            let _ = toggle_mute(&enumerator);
                        }
                        AudioCommand::ToggleMicMute => {
                            let _ = toggle_mic_mute(&enumerator);
                        }
                        AudioCommand::ToggleMicMuteWithHud => {
                            let _ = toggle_mic_mute(&enumerator);
                            if let Some(now_muted) = read_default_mic_mute(&enumerator)
                                && flags.status_hud_enabled()
                            {
                                let _ = app.emit(
                                    "island://status-hud",
                                    StatusHudEvent {
                                        kind: "micMute".into(),
                                        label: "Microphone".into(),
                                        detail: if now_muted {
                                            "Muted".into()
                                        } else {
                                            "Live".into()
                                        },
                                        active: now_muted,
                                    },
                                );
                            }
                        }
                        AudioCommand::ListAppSessions(reply) => {
                            let _ = reply.send(enumerate_app_sessions(&enumerator));
                            continue;
                        }
                        AudioCommand::SetAppSessionVolume {
                            pid,
                            volume_percent,
                            reply,
                        } => {
                            set_app_session_volume_inner(&enumerator, pid, volume_percent);
                            let _ = reply.send(enumerate_app_sessions(&enumerator));
                            continue;
                        }
                        AudioCommand::ToggleAppSessionMute { pid, reply } => {
                            toggle_app_session_mute_inner(&enumerator, pid);
                            let _ = reply.send(enumerate_app_sessions(&enumerator));
                            continue;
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
                        AudioCommand::CycleDefaultDeviceWithHud => {
                            let current = read_audio_state(&enumerator, true, &[]);
                            if let Some(next_idx) = pick_next_audio_device_index(
                                &current.devices,
                                current.default_device_id.as_deref(),
                            ) {
                                let next_dev = &current.devices[next_idx];
                                if let Err(err) = set_default_audio_endpoint(&next_dev.id) {
                                    tracing::warn!(error = %err, "failed to cycle default audio output");
                                } else {
                                    device_changed = true;
                                    enum_devices = true;
                                    if flags.status_hud_enabled() && !flags.is_screen_locked() {
                                        let _ = app.emit(
                                            "island://status-hud",
                                            StatusHudEvent {
                                                kind: "audio".into(),
                                                label: "Audio Output".into(),
                                                detail: next_dev.name.clone(),
                                                active: true,
                                            },
                                        );
                                    }
                                }
                            } else if flags.status_hud_enabled() && !flags.is_screen_locked() {
                                let _ = app.emit(
                                    "island://status-hud",
                                    StatusHudEvent {
                                        kind: "audio".into(),
                                        label: "Audio Output".into(),
                                        detail: current.default_device_name,
                                        active: false,
                                    },
                                );
                            }
                        }
                        AudioCommand::ExternalVolumeChanged {
                            volume_percent,
                            muted,
                        } => {
                            if !flags.is_expanded()
                                && !flags.is_hidden()
                                && !flags.is_screen_locked()
                            {
                                emit_hud = Some(VolumeHudEvent {
                                    volume_percent,
                                    muted,
                                });
                            }
                        }
                    }

                    let cached_devs = shared.lock().map(|g| g.devices.clone()).unwrap_or_default();
                    let updated = read_audio_state(&enumerator, enum_devices, &cached_devs);
                    publish_if_changed(app, shared, updated);

                    if let Some(hud) = emit_hud {
                        let _ = app.emit("island://volume-hud", hud);
                    }

                    last_state_poll = Instant::now();
                    if enum_devices {
                        last_device_enum = Instant::now();
                    }
                    if device_changed {
                        cached_meter = activate_peak_meter(&enumerator);
                        _vol_notify_guard = attach_volume_callback(&enumerator, tx);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if last_state_poll.elapsed() >= Duration::from_millis(3000) {
                        if !flags.is_hidden() && !flags.is_screen_locked() {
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
                                _vol_notify_guard = attach_volume_callback(&enumerator, tx);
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

        // Query default microphone (capture) mute state cleanly without enumerating capture devices.
        if let Some(mic_muted) = read_default_mic_mute(enumerator) {
            state.has_mic = true;
            state.mic_muted = mic_muted;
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

    fn default_capture_volume(enumerator: &IMMDeviceEnumerator) -> Option<IAudioEndpointVolume> {
        // SAFETY: Read-only default capture endpoint lookup on this MTA thread.
        unsafe {
            let dev = enumerator
                .GetDefaultAudioEndpoint(eCapture, eCommunications)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eConsole))
                .ok()?;
            dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
        }
    }

    fn read_default_mic_mute(enumerator: &IMMDeviceEnumerator) -> Option<bool> {
        let ep = default_capture_volume(enumerator)?;
        // SAFETY: `ep` is a live `IAudioEndpointVolume` for the default capture device.
        unsafe { ep.GetMute().ok().map(windows::core::BOOL::as_bool) }
    }

    fn toggle_mic_mute(enumerator: &IMMDeviceEnumerator) -> windows::core::Result<()> {
        if let Some(ep) = default_capture_volume(enumerator) {
            // SAFETY: `ep` is a live capture `IAudioEndpointVolume` on this MTA thread.
            unsafe {
                let cur = ep.GetMute()?.as_bool();
                ep.SetMute(!cur, &ISLAND_AUDIO_CTX_GUID)?;
            }
        }
        Ok(())
    }

    fn set_master_volume(enumerator: &IMMDeviceEnumerator, pct: u8) -> windows::core::Result<()> {
        // SAFETY: `enumerator` and activated `IAudioEndpointVolume` live on this MTA thread.
        unsafe {
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let ep_vol = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
            let scalar = f32::from(pct.min(100)) / 100.0;
            ep_vol.SetMasterVolumeLevelScalar(scalar, &ISLAND_AUDIO_CTX_GUID)?;
            if pct > 0 {
                let _ = ep_vol.SetMute(false, &ISLAND_AUDIO_CTX_GUID);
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
            ep_vol.SetMute(!cur, &ISLAND_AUDIO_CTX_GUID)?;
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

    struct ProcHandleGuard(HANDLE);
    impl Drop for ProcHandleGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() && !self.0.0.is_null() {
                // SAFETY: `self.0` is an owned Win32 process handle from `OpenProcess`.
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    fn process_friendly_name(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        // SAFETY: Read-only limited process info handle wrapped in RAII `ProcHandleGuard`.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let _guard = ProcHandleGuard(handle);
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` is valid writable UTF-16 storage bounded by `len`.
        unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &raw mut len,
            )
        }
        .ok()?;
        let full = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
        let stem = std::path::Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())?;
        Some(super::prettify_app_name(stem))
    }

    fn enumerate_app_sessions(enumerator: &IMMDeviceEnumerator) -> Vec<AppAudioSession> {
        // SAFETY: Activating `IAudioSessionManager2` and enumerating active render sessions on MTA thread.
        unsafe {
            let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
                return Vec::new();
            };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                return Vec::new();
            };
            let Ok(list) = mgr.GetSessionEnumerator() else {
                return Vec::new();
            };
            let count = list.GetCount().unwrap_or(0);
            let mut by_pid: std::collections::HashMap<u32, AppAudioSession> =
                std::collections::HashMap::new();

            for i in 0..count {
                let Ok(ctrl) = list.GetSession(i) else {
                    continue;
                };
                let state = ctrl.GetState().unwrap_or(AudioSessionStateExpired);
                if state == AudioSessionStateExpired {
                    continue;
                }
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                if pid == 0 {
                    continue;
                }
                let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() else {
                    continue;
                };

                let display_name = ctrl.GetDisplayName().ok().and_then(|raw| {
                    let guard = CoTaskMemStr(raw);
                    let s = guard.0.to_string().ok()?;
                    let trimmed = s.trim();
                    if trimmed.is_empty() || trimmed.starts_with('@') {
                        None
                    } else {
                        Some(trimmed.to_owned())
                    }
                });
                let name = display_name
                    .or_else(|| process_friendly_name(pid))
                    .unwrap_or_else(|| format!("App #{pid}"));

                let volume_percent =
                    (vol.GetMasterVolume().unwrap_or(1.0).clamp(0.0, 1.0) * 100.0).round() as u8;
                let muted = vol
                    .GetMute()
                    .map(windows::core::BOOL::as_bool)
                    .unwrap_or(false);
                let active = state == AudioSessionStateActive;

                by_pid
                    .entry(pid)
                    .and_modify(|existing| {
                        existing.active |= active;
                        if active {
                            existing.volume_percent = volume_percent;
                            existing.muted = muted;
                        }
                    })
                    .or_insert(AppAudioSession {
                        pid,
                        name,
                        volume_percent,
                        muted,
                        active,
                    });
            }

            let mut sessions: Vec<AppAudioSession> = by_pid.into_values().collect();
            sessions.sort_by(|a, b| {
                b.active.cmp(&a.active).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
            });
            sessions.truncate(12);
            sessions
        }
    }

    fn set_app_session_volume_inner(enumerator: &IMMDeviceEnumerator, target_pid: u32, pct: u8) {
        let scalar = f32::from(pct.min(100)) / 100.0;
        // SAFETY: Updating `ISimpleAudioVolume` for matching process audio sessions on MTA thread.
        unsafe {
            let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
                return;
            };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                return;
            };
            let Ok(list) = mgr.GetSessionEnumerator() else {
                return;
            };
            let count = list.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(ctrl) = list.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                if ctrl2.GetProcessId().unwrap_or(0) != target_pid {
                    continue;
                }
                if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    let _ = vol.SetMasterVolume(scalar, &ISLAND_AUDIO_CTX_GUID);
                    if pct > 0 {
                        let _ = vol.SetMute(false, &ISLAND_AUDIO_CTX_GUID);
                    }
                }
            }
        }
    }

    fn toggle_app_session_mute_inner(enumerator: &IMMDeviceEnumerator, target_pid: u32) {
        // SAFETY: Toggling `ISimpleAudioVolume::SetMute` for matching process sessions on MTA thread.
        unsafe {
            let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
                return;
            };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                return;
            };
            let Ok(list) = mgr.GetSessionEnumerator() else {
                return;
            };
            let count = list.GetCount().unwrap_or(0);
            let mut desired_mute: Option<bool> = None;
            for i in 0..count {
                let Ok(ctrl) = list.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                if ctrl2.GetProcessId().unwrap_or(0) != target_pid {
                    continue;
                }
                if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    let next = *desired_mute.get_or_insert_with(|| {
                        !vol.GetMute()
                            .map(windows::core::BOOL::as_bool)
                            .unwrap_or(false)
                    });
                    let _ = vol.SetMute(next, &ISLAND_AUDIO_CTX_GUID);
                }
            }
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn prettify_app_name(stem: &str) -> String {
    match stem.trim().to_ascii_lowercase().as_str() {
        "msedge" => "Edge".into(),
        "chrome" => "Chrome".into(),
        "firefox" => "Firefox".into(),
        "brave" => "Brave".into(),
        "opera" => "Opera".into(),
        "spotify" => "Spotify".into(),
        "discord" => "Discord".into(),
        "vlc" => "VLC".into(),
        "code" => "VS Code".into(),
        "teams" | "ms-teams" => "Teams".into(),
        "zoom" => "Zoom".into(),
        "obs64" | "obs32" => "OBS Studio".into(),
        "steamwebhelper" | "steam" => "Steam".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => "App".into(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::prettify_app_name;

    #[test]
    fn prettifies_common_audio_process_names() {
        assert_eq!(prettify_app_name("msedge"), "Edge");
        assert_eq!(prettify_app_name("Spotify"), "Spotify");
        assert_eq!(prettify_app_name("obs64"), "OBS Studio");
        assert_eq!(prettify_app_name("musicbee"), "Musicbee");
    }
}
