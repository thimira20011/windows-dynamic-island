//! Win32 CPU and RAM sampler using `GetSystemTimes` and `GlobalMemoryStatusEx`.

use std::mem::size_of;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;

pub struct WindowsStatsSampler {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    has_prev_cpu: bool,
}

impl WindowsStatsSampler {
    pub fn new() -> Self {
        let mut sampler = Self {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            has_prev_cpu: false,
        };
        // Prime the initial CPU sample so the first UI tick produces a real delta.
        let _ = sampler.sample_cpu();
        sampler
    }

    /// Returns `(cpu_percent, ram_used_gb, ram_total_gb, ram_percent)`.
    pub fn sample(&mut self) -> (f32, f32, f32, f32) {
        let cpu = self.sample_cpu();
        let (ram_used_gb, ram_total_gb, ram_percent) = Self::sample_memory();
        (cpu, ram_used_gb, ram_total_gb, ram_percent)
    }

    fn sample_cpu(&mut self) -> f32 {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();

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

        // On Windows, `kernel` includes `idle` time.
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

        if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_err() {
            return (0.0, 0.0, 0.0);
        }

        let total_gb = (mem.ullTotalPhys as f64 / BYTES_PER_GIB) as f32;
        let used_bytes = mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys);
        let used_gb = (used_bytes as f64 / BYTES_PER_GIB) as f32;
        let percent = if mem.ullTotalPhys > 0 {
            ((used_bytes as f64 / mem.ullTotalPhys as f64) * 100.0) as f32
        } else {
            mem.dwMemoryLoad as f32
        };

        (used_gb, total_gb, percent)
    }
}

#[inline]
fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}
