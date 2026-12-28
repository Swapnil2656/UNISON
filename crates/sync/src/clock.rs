//! Clock synchronization algorithm
//!
//! Maintains a smoothed estimate of the clock offset between host and client,
//! with outlier rejection and drift detection.

use std::collections::VecDeque;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

/// A single clock synchronization measurement
#[derive(Debug, Clone, Copy)]
pub struct SyncMeasurement {
    /// Round-trip time in nanoseconds
    pub rtt_ns: i64,
    /// Clock offset in nanoseconds: host clock minus local clock
    /// (positive = the host's clock is ahead of this device's clock)
    pub offset_ns: i64,
    /// Timestamp when this measurement was taken (local monotonic, nanos)
    pub measured_at_ns: u64,
}

/// Synchronization state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncState {
    /// No measurements yet
    Unsynchronized,
    /// Collecting initial measurements
    Synchronizing,
    /// Stable synchronization achieved
    Synchronized,
    /// Clock drift exceeds threshold
    Drifting,
    /// Lost contact with host
    Lost,
}

/// Synchronization diagnostics (exposed to the UI)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncDiagnostics {
    pub state: SyncState,
    /// Smoothed clock offset (host minus local) in milliseconds
    pub offset_ms: f64,
    /// Average RTT in milliseconds
    pub rtt_ms: f64,
    /// Drift rate in ms/s
    pub drift_ms_per_sec: f64,
    /// Number of valid measurements
    pub measurement_count: usize,
}

/// Clock synchronization engine
pub struct ClockSync {
    /// Sliding window of recent measurements
    measurements: VecDeque<SyncMeasurement>,
    /// Maximum window size
    window_size: usize,
    /// Current smoothed offset (nanoseconds)
    smoothed_offset_ns: f64,
    /// EMA smoothing factor
    alpha: f64,
    /// Current state
    state: SyncState,
    /// Minimum measurements before declaring synchronized
    min_measurements: usize,
    /// Drift rate in ns/s (estimated)
    drift_rate_ns_per_sec: f64,
    /// Whether the first smoothed value has been set
    initialized: bool,
}

impl ClockSync {
    /// Create a new clock synchronization engine
    pub fn new() -> Self {
        Self {
            measurements: VecDeque::with_capacity(20),
            window_size: 20,
            smoothed_offset_ns: 0.0,
            alpha: 0.1,
            state: SyncState::Unsynchronized,
            min_measurements: 5,
            drift_rate_ns_per_sec: 0.0,
            initialized: false,
        }
    }

    /// Process a four-timestamp exchange result.
    ///
    /// The exchange is started by this device (the client), so:
    ///
    /// `t1`: local send time (local clock, nanos)
    /// `t2`: host receive time (host clock, nanos)
    /// `t3`: host send time (host clock, nanos)
    /// `t4`: local receive time (local clock, nanos)
    ///
    /// The resulting offset is `host clock - local clock`.
    pub fn add_measurement(&mut self, t1: u64, t2: u64, t3: u64, t4: u64) {
        let t1 = t1 as i64;
        let t2 = t2 as i64;
        let t3 = t3 as i64;
        let t4 = t4 as i64;

        let rtt_ns = (t4 - t1) - (t3 - t2);
        let offset_ns = ((t2 - t1) + (t3 - t4)) / 2;

        // Reject negative RTT (impossible, indicates bad measurement)
        if rtt_ns < 0 {
            warn!(rtt_ns, "Rejecting measurement with negative RTT");
            return;
        }

        let measurement = SyncMeasurement {
            rtt_ns,
            offset_ns,
            measured_at_ns: t4 as u64,
        };

        // Add to window
        if self.measurements.len() >= self.window_size {
            self.measurements.pop_front();
        }
        self.measurements.push_back(measurement);

        // Filter and update
        self.update_estimate();
        self.update_drift();
        self.update_state();

        debug!(
            offset_ms = self.offset_ms(),
            rtt_ms = rtt_ns as f64 / 1_000_000.0,
            drift_ms_s = self.drift_rate_ns_per_sec / 1_000_000.0,
            state = ?self.state,
            "Clock sync update"
        );
    }

    fn update_estimate(&mut self) {
        if self.measurements.is_empty() {
            return;
        }

        // Calculate median RTT for outlier rejection
        let mut rtts: Vec<i64> = self.measurements.iter().map(|m| m.rtt_ns).collect();
        rtts.sort_unstable();
        let median_rtt = rtts[rtts.len() / 2];

        // Reject measurements with RTT > 2x median
        let threshold = (median_rtt as f64 * 2.0).max(1_000_000.0); // at least 1ms threshold
        let valid: Vec<&SyncMeasurement> = self
            .measurements
            .iter()
            .filter(|m| (m.rtt_ns as f64) < threshold)
            .collect();

        if valid.is_empty() {
            return;
        }

        // Weighted median of offsets, weighted by 1/RTT
        let mut weighted_offsets: Vec<(f64, f64)> = valid
            .iter()
            .map(|m| {
                let weight = 1.0 / (m.rtt_ns as f64).max(1.0);
                (m.offset_ns as f64, weight)
            })
            .collect();
        weighted_offsets.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

        let total_weight: f64 = weighted_offsets.iter().map(|(_, w)| w).sum();
        let half_weight = total_weight / 2.0;
        let mut cumulative = 0.0;
        let mut median_offset = weighted_offsets[0].0;

        for (offset, weight) in &weighted_offsets {
            cumulative += weight;
            if cumulative >= half_weight {
                median_offset = *offset;
                break;
            }
        }

        // Apply EMA smoothing
        if !self.initialized {
            self.smoothed_offset_ns = median_offset;
            self.initialized = true;
        } else {
            self.smoothed_offset_ns =
                self.alpha * median_offset + (1.0 - self.alpha) * self.smoothed_offset_ns;
        }
    }

    fn update_drift(&mut self) {
        if self.measurements.len() < 3 {
            self.drift_rate_ns_per_sec = 0.0;
            return;
        }

        // Filter out high-RTT outliers using the same threshold as update_estimate
        // so a single Wi-Fi latency spike does not falsely trigger Drifting.
        let mut rtts: Vec<i64> = self.measurements.iter().map(|m| m.rtt_ns).collect();
        rtts.sort_unstable();
        let median_rtt = rtts[rtts.len() / 2];
        let threshold = (median_rtt as f64 * 2.0).max(1_000_000.0);

        // Linear regression of offset vs time over the last N valid measurements
        let recent: Vec<&SyncMeasurement> = self
            .measurements
            .iter()
            .rev()
            .filter(|m| (m.rtt_ns as f64) < threshold)
            .take(10)
            .collect();

        if recent.len() < 3 {
            self.drift_rate_ns_per_sec = 0.0;
            return;
        }

        let first_time = recent.last().unwrap().measured_at_ns as f64;
        let times: Vec<f64> = recent
            .iter()
            .map(|m| (m.measured_at_ns as f64 - first_time) / 1_000_000_000.0)
            .collect();
        let offsets: Vec<f64> = recent.iter().map(|m| m.offset_ns as f64).collect();

        let n_f = times.len() as f64;
        let sum_t: f64 = times.iter().sum();
        let sum_o: f64 = offsets.iter().sum();
        let sum_to: f64 = times.iter().zip(offsets.iter()).map(|(t, o)| t * o).sum();
        let sum_tt: f64 = times.iter().map(|t| t * t).sum();

        let denom = n_f * sum_tt - sum_t * sum_t;
        if denom.abs() < f64::EPSILON {
            return;
        }

        let slope = (n_f * sum_to - sum_t * sum_o) / denom;
        self.drift_rate_ns_per_sec = slope;
    }

    fn update_state(&mut self) {
        let valid_count = self.measurements.len();

        if valid_count == 0 {
            self.state = SyncState::Unsynchronized;
        } else if valid_count < self.min_measurements {
            self.state = SyncState::Synchronizing;
        } else if self.drift_rate_ns_per_sec.abs() > 500_000.0 {
            // > 0.5 ms/s drift
            self.state = SyncState::Drifting;
        } else {
            self.state = SyncState::Synchronized;
        }
    }

    /// Get the current smoothed clock offset (host minus local) in nanoseconds
    pub fn offset_ns(&self) -> i64 {
        self.smoothed_offset_ns as i64
    }

    /// Get the current smoothed clock offset in milliseconds
    pub fn offset_ms(&self) -> f64 {
        self.smoothed_offset_ns / 1_000_000.0
    }

    /// Get the current drift rate in ms/s
    pub fn drift_ms_per_sec(&self) -> f64 {
        self.drift_rate_ns_per_sec / 1_000_000.0
    }

    /// Get the current sync state
    pub fn state(&self) -> SyncState {
        self.state
    }

    /// True once enough measurements have been collected to trust the offset.
    /// Audio must not be scheduled before this, or it plays at the wrong time.
    pub fn is_ready(&self) -> bool {
        self.initialized && self.measurements.len() >= self.min_measurements
    }

    /// Convert a host timestamp (nanoseconds) to the equivalent local timestamp.
    ///
    /// The offset is `host - local`, so `local = host - offset`.
    pub fn host_to_local(&self, host_time_ns: u64) -> u64 {
        let local = host_time_ns as i128 - self.smoothed_offset_ns as i128;
        local.clamp(0, u64::MAX as i128) as u64
    }

    /// Convert a local timestamp (nanoseconds) to the equivalent host timestamp
    pub fn local_to_host(&self, local_time_ns: u64) -> u64 {
        let host = local_time_ns as i128 + self.smoothed_offset_ns as i128;
        host.clamp(0, u64::MAX as i128) as u64
    }

    /// Get diagnostics for UI display
    pub fn diagnostics(&self) -> SyncDiagnostics {
        let avg_rtt = if self.measurements.is_empty() {
            0.0
        } else {
            let sum: i64 = self.measurements.iter().map(|m| m.rtt_ns).sum();
            sum as f64 / self.measurements.len() as f64 / 1_000_000.0
        };

        SyncDiagnostics {
            state: self.state,
            offset_ms: self.offset_ms(),
            rtt_ms: avg_rtt,
            drift_ms_per_sec: self.drift_ms_per_sec(),
            measurement_count: self.measurements.len(),
        }
    }

    /// Mark as lost (e.g. no sync response for too long)
    pub fn mark_lost(&mut self) {
        self.state = SyncState::Lost;
    }

    /// Reset all measurements
    pub fn reset(&mut self) {
        self.measurements.clear();
        self.smoothed_offset_ns = 0.0;
        self.drift_rate_ns_per_sec = 0.0;
        self.initialized = false;
        self.state = SyncState::Unsynchronized;
    }

    /// Suggested sync interval based on current state
    pub fn suggested_interval(&self) -> Duration {
        match self.state {
            SyncState::Unsynchronized | SyncState::Synchronizing => Duration::from_millis(100),
            SyncState::Synchronized => Duration::from_millis(1000),
            SyncState::Drifting => Duration::from_millis(250),
            SyncState::Lost => Duration::from_millis(100),
        }
    }
}

impl Default for ClockSync {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_perfect_sync() {
        let mut sync = ClockSync::new();

        // Simulate perfect sync: offset = 0, RTT = 10ms
        for i in 0..10u64 {
            let t1 = i * 1_000_000_000; // client sends
            let t2 = t1 + 5_000_000;    // host receives (5ms later)
            let t3 = t2 + 1_000_000;    // host responds (1ms processing)
            let t4 = t3 + 5_000_000;    // client receives (5ms later)
            sync.add_measurement(t1, t2, t3, t4);
        }

        assert!(sync.offset_ms().abs() < 1.0, "Offset should be near 0");
        assert_eq!(sync.state(), SyncState::Synchronized);
    }

    #[test]
    fn test_constant_offset() {
        let mut sync = ClockSync::new();
        let offset = 50_000_000i64; // host clock is 50ms ahead of the client

        for i in 0..10u64 {
            let t1 = i * 1_000_000_000;
            let t2 = (t1 as i64 + offset + 5_000_000) as u64;
            let t3 = t2 + 1_000_000;
            let t4 = (t3 as i64 - offset + 5_000_000) as u64;
            sync.add_measurement(t1, t2, t3, t4);
        }

        let measured_offset = sync.offset_ms();
        assert!(
            (measured_offset - 50.0).abs() < 5.0,
            "Expected ~50ms offset, got {}ms",
            measured_offset
        );
    }

    #[test]
    fn test_negative_rtt_rejected() {
        let mut sync = ClockSync::new();

        // This would produce a negative RTT (bad measurement)
        sync.add_measurement(100, 50, 200, 90);

        assert_eq!(sync.state(), SyncState::Unsynchronized);
    }

    #[test]
    fn test_state_progression() {
        let mut sync = ClockSync::new();
        assert_eq!(sync.state(), SyncState::Unsynchronized);

        // Add a few measurements
        for i in 0..3u64 {
            let t1 = i * 100_000_000;
            let t2 = t1 + 5_000_000;
            let t3 = t2 + 1_000_000;
            let t4 = t3 + 5_000_000;
            sync.add_measurement(t1, t2, t3, t4);
        }
        assert_eq!(sync.state(), SyncState::Synchronizing);

        // Add more to cross threshold
        for i in 3..10u64 {
            let t1 = i * 100_000_000;
            let t2 = t1 + 5_000_000;
            let t3 = t2 + 1_000_000;
            let t4 = t3 + 5_000_000;
            sync.add_measurement(t1, t2, t3, t4);
        }
        assert_eq!(sync.state(), SyncState::Synchronized);
    }

    /// Simulate a client whose clock differs from the host's by `host_minus_local`
    /// and run enough exchanges over a symmetric 2ms link to synchronize.
    fn synced_with_offset(host_minus_local: i64) -> ClockSync {
        let mut sync = ClockSync::new();
        let base: i64 = 1_000_000_000_000; // keep both clocks comfortably positive
        for i in 0..10i64 {
            let t1 = base + i * 100_000_000; // local clock: request sent
            let t2 = t1 + 2_000_000 + host_minus_local; // host clock: request received
            let t3 = t2 + 500_000; // host clock: response sent
            let t4 = t3 - host_minus_local + 2_000_000; // local clock: response received
            sync.add_measurement(t1 as u64, t2 as u64, t3 as u64, t4 as u64);
        }
        sync
    }

    #[test]
    fn test_host_to_local_when_host_clock_is_ahead() {
        // Host clock reads 10ms more than the local clock at the same instant.
        let sync = synced_with_offset(10_000_000);
        assert!((sync.offset_ms() - 10.0).abs() < 0.01);

        // So the instant the host calls 5.000s is 4.990s on the local clock.
        let host_time: u64 = 5_000_000_000;
        let local_time = sync.host_to_local(host_time);
        assert_eq!(local_time as i64 - host_time as i64, -10_000_000);
        assert_eq!(sync.local_to_host(local_time), host_time);
    }

    #[test]
    fn test_host_to_local_when_host_clock_is_behind() {
        let sync = synced_with_offset(-250_000_000);
        assert!((sync.offset_ms() + 250.0).abs() < 0.01);

        let host_time: u64 = 5_000_000_000;
        let local_time = sync.host_to_local(host_time);
        assert_eq!(local_time as i64 - host_time as i64, 250_000_000);
    }

    #[test]
    fn test_not_ready_until_enough_measurements() {
        let mut sync = ClockSync::new();
        assert!(!sync.is_ready());
        for i in 0..4u64 {
            let t1 = i * 100_000_000;
            sync.add_measurement(t1, t1 + 5_000_000, t1 + 6_000_000, t1 + 11_000_000);
        }
        assert!(!sync.is_ready());
        let t1 = 4 * 100_000_000;
        sync.add_measurement(t1, t1 + 5_000_000, t1 + 6_000_000, t1 + 11_000_000);
        assert!(sync.is_ready());
        sync.reset();
        assert!(!sync.is_ready());
    }

    #[test]
    fn test_diagnostics() {
        let sync = ClockSync::new();
        let diag = sync.diagnostics();
        assert_eq!(diag.state, SyncState::Unsynchronized);
        assert_eq!(diag.measurement_count, 0);
    }

    #[test]
    fn test_reset() {
        let mut sync = ClockSync::new();

        for i in 0..10u64 {
            let t1 = i * 100_000_000;
            sync.add_measurement(t1, t1 + 5_000_000, t1 + 6_000_000, t1 + 11_000_000);
        }
        assert_eq!(sync.state(), SyncState::Synchronized);

        sync.reset();
        assert_eq!(sync.state(), SyncState::Unsynchronized);
    }
}
