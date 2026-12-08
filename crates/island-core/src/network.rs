//! Zero-unsafe per-interface network throughput tracker and compact speed formatter.
//!
//! Tracks 64-bit `(InOctets, OutOctets)` counters keyed by Windows `NET_LUID` value so connecting,
//! disconnecting, or switching adapters (Wi-Fi <-> Ethernet <-> VPN) never produces bogus spikes.

use std::collections::HashMap;

/// Snapshot of a single active network interface's cumulative 64-bit byte counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterfaceSample {
    pub luid: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// Real-time aggregate download and upload throughput in bytes per second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NetworkSpeed {
    pub down_bps: u64,
    pub up_bps: u64,
}

/// Stateful per-interface delta calculator with zero heap allocations after warmup.
#[derive(Debug, Default)]
pub struct NetworkRateTracker {
    prev: HashMap<u64, (u64, u64)>,
    initialized: bool,
}

impl NetworkRateTracker {
    #[must_use]
    pub fn new() -> Self {
        Self {
            prev: HashMap::with_capacity(8),
            initialized: false,
        }
    }

    /// Updates internal baselines from `samples` over elapsed duration `dt_secs` and returns
    /// instantaneous aggregate `(down_bps, up_bps)`.
    ///
    /// - First sample initializes baselines and returns `0 B/s` (never spikes from boot counters).
    /// - Newly connected interfaces establish a baseline on their first tick (`delta = 0`).
    /// - Counter resets (`cur < prev`) safely saturate to `0`.
    pub fn update(&mut self, samples: &[InterfaceSample], dt_secs: f64) -> NetworkSpeed {
        if !self.initialized || !dt_secs.is_finite() || dt_secs <= 0.05 {
            self.prev.clear();
            for s in samples {
                self.prev.insert(s.luid, (s.rx_bytes, s.tx_bytes));
            }
            self.initialized = true;
            return NetworkSpeed::default();
        }

        let mut delta_rx: u64 = 0;
        let mut delta_tx: u64 = 0;

        for s in samples {
            if let Some(&(prev_rx, prev_tx)) = self.prev.get(&s.luid) {
                delta_rx = delta_rx.saturating_add(s.rx_bytes.saturating_sub(prev_rx));
                delta_tx = delta_tx.saturating_add(s.tx_bytes.saturating_sub(prev_tx));
            }
            self.prev.insert(s.luid, (s.rx_bytes, s.tx_bytes));
        }

        // Prevent unbounded map growth across long sessions with transient adapters.
        if self.prev.len() > 32 {
            self.prev
                .retain(|luid, _| samples.iter().any(|s| s.luid == *luid));
        }

        NetworkSpeed {
            down_bps: ((delta_rx as f64) / dt_secs).round().max(0.0) as u64,
            up_bps: ((delta_tx as f64) / dt_secs).round().max(0.0) as u64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sample_establishes_baseline_with_zero_rate() {
        let mut tracker = NetworkRateTracker::new();
        let speed = tracker.update(
            &[InterfaceSample {
                luid: 1,
                rx_bytes: 50_000_000,
                tx_bytes: 12_000_000,
            }],
            1.0,
        );
        assert_eq!(speed, NetworkSpeed::default());
    }

    #[test]
    fn computes_exact_delta_and_ignores_newly_connected_adapter_spike() {
        let mut tracker = NetworkRateTracker::new();
        let _ = tracker.update(
            &[InterfaceSample {
                luid: 10,
                rx_bytes: 1_000,
                tx_bytes: 500,
            }],
            1.0,
        );

        // Adapter 10 transfers +2000 rx / +400 tx in 1.0s; Adapter 20 newly plugs in with 9 GB lifetime bytes.
        let speed = tracker.update(
            &[
                InterfaceSample {
                    luid: 10,
                    rx_bytes: 3_000,
                    tx_bytes: 900,
                },
                InterfaceSample {
                    luid: 20,
                    rx_bytes: 9_000_000_000,
                    tx_bytes: 3_000_000_000,
                },
            ],
            1.0,
        );
        assert_eq!(
            speed,
            NetworkSpeed {
                down_bps: 2_000,
                up_bps: 400
            }
        );

        // Next tick (0.5s): both adapters contribute cleanly.
        let speed2 = tracker.update(
            &[
                InterfaceSample {
                    luid: 10,
                    rx_bytes: 4_000,
                    tx_bytes: 1_100,
                },
                InterfaceSample {
                    luid: 20,
                    rx_bytes: 9_000_005_000,
                    tx_bytes: 3_000_001_000,
                },
            ],
            0.5,
        );
        assert_eq!(
            speed2,
            NetworkSpeed {
                down_bps: 12_000,
                up_bps: 2_400
            }
        );
    }

    #[test]
    fn counter_reset_saturates_to_zero_without_underflow() {
        let mut tracker = NetworkRateTracker::new();
        let _ = tracker.update(
            &[InterfaceSample {
                luid: 7,
                rx_bytes: 10_000,
                tx_bytes: 8_000,
            }],
            1.0,
        );
        let speed = tracker.update(
            &[InterfaceSample {
                luid: 7,
                rx_bytes: 100,
                tx_bytes: 50,
            }],
            1.0,
        );
        assert_eq!(speed, NetworkSpeed::default());
    }
}
