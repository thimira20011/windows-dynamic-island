//! Live local clock and CPU/RAM telemetry for the Dynamic Island idle state.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Local;

#[cfg(windows)]
mod windows_sys;

/// Snapshot of system metrics and formatted local clock strings.
#[derive(Debug, Clone)]
pub struct SystemStats {
    pub cpu_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: f32,
    pub time_short: String,
    pub time_full: String,
    pub date_label: String,
}

impl Default for SystemStats {
    fn default() -> Self {
        let now = Local::now();
        Self {
            cpu_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_percent: 0.0,
            time_short: now.format("%H:%M").to_string(),
            time_full: now.format("%H:%M:%S").to_string(),
            date_label: now.format("%a, %b %-d").to_string(),
        }
    }
}

pub type SharedSystemStats = Arc<Mutex<SystemStats>>;

/// Spawns a low-overhead 1 Hz background worker that updates CPU, RAM, and local clock.
pub fn spawn_stats_poller(ctx: egui::Context) -> SharedSystemStats {
    let shared = Arc::new(Mutex::new(SystemStats::default()));
    let worker_state = Arc::clone(&shared);

    let _ = std::thread::Builder::new()
        .name("island-sys-stats".into())
        .spawn(move || {
            let mut sampler = PlatformSampler::new();
            loop {
                let (cpu_percent, ram_used_gb, ram_total_gb, ram_percent) = sampler.sample();
                let now = Local::now();

                if let Ok(mut guard) = worker_state.lock() {
                    guard.cpu_percent = cpu_percent.clamp(0.0, 100.0);
                    guard.ram_used_gb = ram_used_gb;
                    guard.ram_total_gb = ram_total_gb;
                    guard.ram_percent = ram_percent.clamp(0.0, 100.0);
                    guard.time_short = now.format("%H:%M").to_string();
                    guard.time_full = now.format("%H:%M:%S").to_string();
                    guard.date_label = now.format("%a, %b %-d").to_string();
                }

                ctx.request_repaint();
                std::thread::sleep(Duration::from_secs(1));
            }
        });

    shared
}

#[cfg(windows)]
use windows_sys::WindowsStatsSampler as PlatformSampler;

#[cfg(not(windows))]
struct PlatformSampler;

#[cfg(not(windows))]
impl PlatformSampler {
    fn new() -> Self {
        Self
    }

    fn sample(&mut self) -> (f32, f32, f32, f32) {
        (0.0, 0.0, 0.0, 0.0)
    }
}
