//! 1 Hz local clock, CPU, RAM, and battery telemetry worker.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Local;
use island_core::SystemTelemetry;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

pub type SharedTelemetry = Arc<Mutex<SystemTelemetry>>;

/// Spawns a low-overhead 1 Hz background worker emitting `island://telemetry-update`.
pub fn spawn_telemetry_worker(app: AppHandle, cancel: CancellationToken) -> SharedTelemetry {
    let shared = Arc::new(Mutex::new(SystemTelemetry::default()));
    let worker_state = Arc::clone(&shared);

    let spawn_result = std::thread::Builder::new()
        .name("island-telemetry".into())
        .spawn(move || {
            let mut sampler = PlatformSampler::new();
            let mut last_emitted: Option<(String, u8, u8, Option<u8>, bool)> = None;
            while !cancel.is_cancelled() {
                let sample = sampler.sample();
                let now = Local::now();

                let cpu_clamped = sample.cpu_percent.clamp(0.0, 100.0);
                let ram_clamped = sample.ram_percent.clamp(0.0, 100.0);
                let time_full = now.format("%H:%M:%S").to_string();

                let next = SystemTelemetry {
                    cpu_percent: cpu_clamped,
                    ram_used_gb: sample.ram_used_gb,
                    ram_total_gb: sample.ram_total_gb,
                    ram_percent: ram_clamped,
                    battery_percent: sample.battery_percent,
                    is_charging: sample.is_charging,
                    time_short: now.format("%H:%M").to_string(),
                    time_full: time_full.clone(),
                    date_label: now.format("%a, %b %-d").to_string(),
                };

                if let Ok(mut guard) = worker_state.lock() {
                    *guard = next.clone();
                }

                let sig = (
                    time_full,
                    cpu_clamped.round() as u8,
                    ram_clamped.round() as u8,
                    sample.battery_percent,
                    sample.is_charging,
                );
                if last_emitted.as_ref() != Some(&sig) {
                    last_emitted = Some(sig);
                    let _ = app.emit("island://telemetry-update", next);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });

    if let Err(err) = spawn_result {
        tracing::error!(error = %err, "failed to spawn telemetry worker thread");
    }

    shared
}

struct Sample {
    cpu_percent: f32,
    ram_used_gb: f32,
    ram_total_gb: f32,
    ram_percent: f32,
    battery_percent: Option<u8>,
    is_charging: bool,
}

#[cfg(windows)]
mod win32 {
    use std::mem::size_of;

    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;

    use super::Sample;

    const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;

    pub struct PlatformSampler {
        prev_idle: u64,
        prev_kernel: u64,
        prev_user: u64,
        has_prev_cpu: bool,
    }

    impl PlatformSampler {
        pub fn new() -> Self {
            let mut s = Self {
                prev_idle: 0,
                prev_kernel: 0,
                prev_user: 0,
                has_prev_cpu: false,
            };
            let _ = s.sample_cpu();
            s
        }

        pub fn sample(&mut self) -> Sample {
            let cpu_percent = self.sample_cpu();
            let (ram_used_gb, ram_total_gb, ram_percent) = Self::sample_memory();
            let (battery_percent, is_charging) = Self::sample_battery();
            Sample {
                cpu_percent,
                ram_used_gb,
                ram_total_gb,
                ram_percent,
                battery_percent,
                is_charging,
            }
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

        fn sample_battery() -> (Option<u8>, bool) {
            let mut power = SYSTEM_POWER_STATUS::default();
            // SAFETY: `power` is a valid stack-allocated `SYSTEM_POWER_STATUS`.
            if unsafe { GetSystemPowerStatus(&mut power) }.is_err() {
                return (None, false);
            }
            // 255 indicates no battery or unknown level (e.g. desktop PC).
            let percent = (power.BatteryLifePercent <= 100).then_some(power.BatteryLifePercent);
            let is_charging = power.ACLineStatus == 1 || (power.BatteryFlag & 8) != 0;
            (percent, is_charging)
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

    const fn sample(&mut self) -> Sample {
        Sample {
            cpu_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_percent: 0.0,
            battery_percent: None,
            is_charging: false,
        }
    }
}
