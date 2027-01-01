//! 1 Hz local clock, CPU, RAM, battery, and network speed telemetry worker.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Local;
use island_core::{PowerAlertTracker, SystemTelemetry, decide_telemetry_plan};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

use crate::state::RuntimeFlags;

pub type SharedTelemetry = Arc<Mutex<SystemTelemetry>>;

/// Quantizes tiny background ARP/mDNS noise (< 512 B/s) to 0 while collapsed so idle NICs
/// do not trigger constant React re-renders.
const COMPACT_NET_DEADBAND_BPS: u64 = 512;

/// Spawns a mode-adaptive background telemetry worker emitting `island://telemetry-update` and
/// instant charger/battery micro-HUD alerts (`island://status-hud`) woken immediately by
/// `WM_POWERBROADCAST` (`PBT_APMPOWERSTATUSCHANGE`):
/// - Fullscreen hidden / OLED Stealth: 4s battery-only power check, 0 CPU/RAM/NIC queries, 0 IPC.
/// - Collapsed Compact Pill: skips RAM, skips CPU on laptops, skips `GetIfTable2` unless network
///   speed is enabled, sleeping 2s–4s with `HH:MM` deduplication.
/// - Expanded Hub: full 1 Hz live clock (`HH:MM:SS`), CPU/RAM, and dual-trace network telemetry.
pub fn spawn_telemetry_worker(
    app: AppHandle,
    flags: Arc<RuntimeFlags>,
    cancel: CancellationToken,
) -> (SharedTelemetry, SyncSender<()>) {
    let shared = Arc::new(Mutex::new(SystemTelemetry::default()));
    let worker_state = Arc::clone(&shared);
    let (wake_tx, wake_rx) = mpsc::sync_channel::<()>(2);

    let cancel_waker = cancel.clone();
    let shutdown_tx = wake_tx.clone();
    tauri::async_runtime::spawn(async move {
        cancel_waker.cancelled().await;
        let _ = shutdown_tx.try_send(());
    });

    let spawn_result = std::thread::Builder::new()
        .name("island-telemetry".into())
        .spawn(move || {
            let mut sampler = PlatformSampler::new();
            let mut power_alerts = PowerAlertTracker::default();
            let mut last_emitted: Option<EmittedSignature> = None;
            while !cancel.is_cancelled() {
                let (battery_percent, is_charging, battery_eta_secs) =
                    PlatformSampler::sample_battery();
                if let Some(hud) =
                    power_alerts.observe(battery_percent, is_charging, battery_eta_secs)
                    && flags.status_hud_enabled()
                    && !flags.is_screen_locked()
                {
                    let _ = app.emit("island://status-hud", hud);
                }

                let sleeping = flags.is_sleeping();
                let expanded = flags.is_expanded();
                let show_net = flags.show_network_speed.load(Ordering::Acquire);
                let plan =
                    decide_telemetry_plan(expanded, sleeping, show_net, battery_percent.is_some());

                if sleeping {
                    sampler.mark_idle_skip();
                    last_emitted = None;
                    match wake_rx.recv_timeout(Duration::from_secs(plan.sleep_secs)) {
                        Ok(()) => while wake_rx.try_recv().is_ok() {},
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    continue;
                }

                let use_24h = flags.use_24_hour_clock();
                let sample = sampler.sample_adaptive(plan, (battery_percent, is_charging));
                let now = Local::now();

                let cpu_clamped = sample.cpu_percent.clamp(0.0, 100.0);
                let ram_clamped = sample.ram_percent.clamp(0.0, 100.0);
                let (time_short, time_full) = if use_24h {
                    (
                        now.format("%H:%M").to_string(),
                        now.format("%H:%M:%S").to_string(),
                    )
                } else {
                    (
                        now.format("%-I:%M %p").to_string(),
                        now.format("%-I:%M:%S %p").to_string(),
                    )
                };

                let next = SystemTelemetry {
                    cpu_percent: cpu_clamped,
                    ram_used_gb: sample.ram_used_gb,
                    ram_total_gb: sample.ram_total_gb,
                    ram_percent: ram_clamped,
                    battery_percent: sample.battery_percent,
                    is_charging: sample.is_charging,
                    net_down_bps: sample.net_down_bps,
                    net_up_bps: sample.net_up_bps,
                    time_short: time_short.clone(),
                    time_full: time_full.clone(),
                    date_label: now.format("%a, %b %-d").to_string(),
                };

                if let Ok(mut guard) = worker_state.lock() {
                    *guard = next.clone();
                }

                // Deduplicate strictly on fields actually visible in the current UI mode.
                let sig = if expanded {
                    EmittedSignature {
                        expanded: true,
                        time_key: time_full,
                        cpu_bucket: cpu_clamped.round() as u8,
                        ram_bucket: ram_clamped.round() as u8,
                        battery_percent: sample.battery_percent,
                        is_charging: sample.is_charging,
                        net_down_bucket: sample.net_down_bps,
                        net_up_bucket: sample.net_up_bps,
                    }
                } else {
                    let net_down_bucket =
                        if !show_net || sample.net_down_bps < COMPACT_NET_DEADBAND_BPS {
                            0
                        } else {
                            sample.net_down_bps / 1024
                        };
                    let net_up_bucket = if !show_net || sample.net_up_bps < COMPACT_NET_DEADBAND_BPS
                    {
                        0
                    } else {
                        sample.net_up_bps / 1024
                    };
                    // Desktop PCs (no battery) render CPU% in the compact pill; bucket to 2% steps.
                    let cpu_bucket = if sample.battery_percent.is_none() {
                        (cpu_clamped.round() as u8) / 2
                    } else {
                        0
                    };
                    EmittedSignature {
                        expanded: false,
                        time_key: time_short,
                        cpu_bucket,
                        ram_bucket: 0,
                        battery_percent: sample.battery_percent,
                        is_charging: sample.is_charging,
                        net_down_bucket,
                        net_up_bucket,
                    }
                };

                if last_emitted.as_ref() != Some(&sig) {
                    last_emitted = Some(sig);
                    let _ = app.emit("island://telemetry-update", next);
                }

                match wake_rx.recv_timeout(Duration::from_secs(plan.sleep_secs)) {
                    Ok(()) => while wake_rx.try_recv().is_ok() {},
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });

    if let Err(err) = spawn_result {
        tracing::error!(error = %err, "failed to spawn telemetry worker thread");
    }

    (shared, wake_tx)
}

#[derive(PartialEq, Eq)]
struct EmittedSignature {
    expanded: bool,
    time_key: String,
    cpu_bucket: u8,
    ram_bucket: u8,
    battery_percent: Option<u8>,
    is_charging: bool,
    net_down_bucket: u64,
    net_up_bucket: u64,
}

struct Sample {
    cpu_percent: f32,
    ram_used_gb: f32,
    ram_total_gb: f32,
    ram_percent: f32,
    battery_percent: Option<u8>,
    is_charging: bool,
    net_down_bps: u64,
    net_up_bps: u64,
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::time::Instant;

    use island_core::{InterfaceSample, NetworkRateTracker, TelemetrySamplePlan};
    use windows::Win32::Foundation::{ERROR_SUCCESS, FILETIME};
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, IF_TYPE_TUNNEL, MIB_IF_TABLE2, MIB_IF_TYPE_LOOPBACK,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;

    use super::Sample;

    const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    /// `MIB_IF_ROW2.InterfaceAndOperStatusFlags` bit 0 (`HardwareInterface`).
    const FLAG_HARDWARE_INTERFACE: u8 = 0x01;
    /// `MIB_IF_ROW2.InterfaceAndOperStatusFlags` bit 1 (`FilterInterface`).
    const FLAG_FILTER_INTERFACE: u8 = 0x02;

    /// RAII guard guaranteeing `FreeMibTable` runs on every exit path.
    struct MibTableGuard(*mut MIB_IF_TABLE2);

    impl Drop for MibTableGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was allocated by `GetIfTable2` and has not been freed yet.
                unsafe {
                    FreeMibTable(self.0.cast::<c_void>());
                }
            }
        }
    }

    pub struct PlatformSampler {
        prev_idle: u64,
        prev_kernel: u64,
        prev_user: u64,
        has_prev_cpu: bool,
        last_cpu: f32,
        last_ram: (f32, f32, f32),
        net_tracker: NetworkRateTracker,
        last_net_sample: Instant,
        net_stale: bool,
        hw_scratch: Vec<InterfaceSample>,
        fallback_scratch: Vec<InterfaceSample>,
    }

    impl PlatformSampler {
        pub fn new() -> Self {
            let mut s = Self {
                prev_idle: 0,
                prev_kernel: 0,
                prev_user: 0,
                has_prev_cpu: false,
                last_cpu: 0.0,
                last_ram: (0.0, 0.0, 0.0),
                net_tracker: NetworkRateTracker::new(),
                last_net_sample: Instant::now(),
                net_stale: true,
                hw_scratch: Vec::with_capacity(8),
                fallback_scratch: Vec::with_capacity(8),
            };
            let _ = s.sample_cpu();
            s.last_ram = Self::sample_memory();
            s
        }

        /// Marks cached delta counters as stale when entering sleep/hidden mode so waking up
        /// establishes fresh baselines without false CPU or network spikes.
        pub fn mark_idle_skip(&mut self) {
            self.has_prev_cpu = false;
            self.net_stale = true;
        }

        pub fn sample_adaptive(
            &mut self,
            plan: TelemetrySamplePlan,
            (battery_percent, is_charging): (Option<u8>, bool),
        ) -> Sample {
            if plan.sample_cpu {
                self.last_cpu = self.sample_cpu();
            } else {
                self.has_prev_cpu = false;
            }
            if plan.sample_mem {
                self.last_ram = Self::sample_memory();
            }
            let (net_down_bps, net_up_bps) = if plan.sample_net {
                if self.net_stale {
                    self.net_tracker = NetworkRateTracker::new();
                    self.last_net_sample = Instant::now();
                    let _ = self.sample_network();
                    self.net_stale = false;
                    (0, 0)
                } else {
                    self.sample_network()
                }
            } else {
                self.net_stale = true;
                (0, 0)
            };

            Sample {
                cpu_percent: self.last_cpu,
                ram_used_gb: self.last_ram.0,
                ram_total_gb: self.last_ram.1,
                ram_percent: self.last_ram.2,
                battery_percent,
                is_charging,
                net_down_bps,
                net_up_bps,
            }
        }

        /// Queries 64-bit kernel interface octet counters (`GetIfTable2`) with zero per-tick
        /// heap allocation and hardware-interface filtering to prevent double-counting.
        fn sample_network(&mut self) -> (u64, u64) {
            let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            // SAFETY: `GetIfTable2` writes a heap-allocated `MIB_IF_TABLE2` pointer owned until `FreeMibTable`.
            let err = unsafe { GetIfTable2(&mut table_ptr) };
            if err != ERROR_SUCCESS || table_ptr.is_null() {
                return (0, 0);
            }
            let _guard = MibTableGuard(table_ptr);

            self.hw_scratch.clear();
            self.fallback_scratch.clear();

            // SAFETY: `table_ptr` is non-null and initialized by `GetIfTable2`; `Table` contains
            // `NumEntries` contiguous `MIB_IF_ROW2` elements allocated by Windows.
            let rows = unsafe {
                let count = (*table_ptr).NumEntries as usize;
                let first = (*table_ptr).Table.as_ptr();
                std::slice::from_raw_parts(first, count)
            };

            for row in rows {
                if row.OperStatus != IfOperStatusUp {
                    continue;
                }
                if row.Type == MIB_IF_TYPE_LOOPBACK || row.Type == IF_TYPE_TUNNEL {
                    continue;
                }
                let flags = row.InterfaceAndOperStatusFlags._bitfield;
                if (flags & FLAG_FILTER_INTERFACE) != 0 {
                    continue;
                }

                // SAFETY: Reading the `Value: u64` field of `NET_LUID_LH` union is always valid for any bit pattern.
                let luid = unsafe { row.InterfaceLuid.Value };
                let sample = InterfaceSample {
                    luid,
                    rx_bytes: row.InOctets,
                    tx_bytes: row.OutOctets,
                };
                if (flags & FLAG_HARDWARE_INTERFACE) != 0 {
                    self.hw_scratch.push(sample);
                } else {
                    self.fallback_scratch.push(sample);
                }
            }

            let now = Instant::now();
            let dt_secs = now.duration_since(self.last_net_sample).as_secs_f64();
            self.last_net_sample = now;

            let chosen = if !self.hw_scratch.is_empty() {
                &self.hw_scratch
            } else {
                &self.fallback_scratch
            };
            let speed = self.net_tracker.update(chosen, dt_secs);
            (speed.down_bps, speed.up_bps)
        }

        fn sample_cpu(&mut self) -> f32 {
            let mut idle = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();

            // SAFETY: Pointers refer to valid stack-allocated `FILETIME` structs.
            let ok = unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }
                .is_ok();
            if !ok {
                return 0.0;
            }

            let idle_ticks = filetime_to_u64(idle);
            let kernel_ticks = filetime_to_u64(kernel);
            let user_ticks = filetime_to_u64(user);

            if !self.has_prev_cpu {
                self.prev_idle = idle_ticks;
                self.prev_kernel = kernel_ticks;
                self.prev_user = user_ticks;
                self.has_prev_cpu = true;
                return 0.0;
            }

            let idle_delta = idle_ticks.saturating_sub(self.prev_idle);
            let kernel_delta = kernel_ticks.saturating_sub(self.prev_kernel);
            let user_delta = user_ticks.saturating_sub(self.prev_user);

            self.prev_idle = idle_ticks;
            self.prev_kernel = kernel_ticks;
            self.prev_user = user_ticks;

            let total = kernel_delta.saturating_add(user_delta);
            if total == 0 {
                return 0.0;
            }

            let busy = total.saturating_sub(idle_delta);
            ((busy as f64 / total as f64) * 100.0) as f32
        }

        fn sample_memory() -> (f32, f32, f32) {
            let mut mem = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };

            // SAFETY: `mem.dwLength` is initialized to exact `size_of::<MEMORYSTATUSEX>()`.
            if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_err() {
                return (0.0, 0.0, 0.0);
            }

            let total_gb = (mem.ullTotalPhys as f64 / BYTES_PER_GIB) as f32;
            let used_bytes = mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys);
            let used_gb = (used_bytes as f64 / BYTES_PER_GIB) as f32;
            let percent = if mem.ullTotalPhys > 0 {
                ((used_bytes as f64 / mem.ullTotalPhys as f64) * 100.0) as f32
            } else {
                f32::from(mem.dwMemoryLoad as u8)
            };

            (used_gb, total_gb, percent)
        }

        pub fn sample_battery() -> (Option<u8>, bool, Option<u32>) {
            let mut power = SYSTEM_POWER_STATUS::default();
            // SAFETY: `power` is a valid stack-allocated `SYSTEM_POWER_STATUS`.
            if unsafe { GetSystemPowerStatus(&mut power) }.is_err() {
                return (None, false, None);
            }
            // 255 indicates no battery or unknown level (e.g. desktop PC).
            let percent = (power.BatteryLifePercent <= 100).then_some(power.BatteryLifePercent);
            let is_charging = power.ACLineStatus == 1 || (power.BatteryFlag & 8) != 0;
            let eta_secs = (power.BatteryLifeTime != u32::MAX && power.BatteryLifeTime > 0)
                .then_some(power.BatteryLifeTime);
            (percent, is_charging, eta_secs)
        }
    }

    #[inline]
    const fn filetime_to_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }
}

#[cfg(windows)]
use win32::PlatformSampler;

#[cfg(not(windows))]
struct PlatformSampler;

#[cfg(not(windows))]
impl PlatformSampler {
    const fn new() -> Self {
        Self
    }

    const fn sample_battery() -> (Option<u8>, bool, Option<u32>) {
        (None, false, None)
    }

    const fn mark_idle_skip(&mut self) {}

    const fn sample_adaptive(
        &mut self,
        _plan: island_core::TelemetrySamplePlan,
        (battery_percent, is_charging): (Option<u8>, bool),
    ) -> Sample {
        Sample {
            cpu_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_percent: 0.0,
            battery_percent,
            is_charging,
            net_down_bps: 0,
            net_up_bps: 0,
        }
    }
}
