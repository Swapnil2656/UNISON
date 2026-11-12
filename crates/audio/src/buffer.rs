//! Jitter buffer
//!
//! Client-side buffer that stores incoming audio packets sorted by timestamp.
//! Absorbs network jitter and provides samples to the playback scheduler.

use std::collections::BTreeMap;
use syncspeaker_protocol::AudioPacket;
use tracing::{debug, warn};

/// A packet this far behind the last one played is not "late": the stream's
/// timeline has restarted.
const STREAM_RESTART_GAP_NS: u64 = 2_000_000_000;

/// Buffer health state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferState {
    /// Buffer is filling up to target level
    Filling,
    /// Buffer at target level, playing normally
    Normal,
    /// Buffer below underrun threshold
    Low,
    /// Buffer exceeded maximum capacity
    Overrun,
}

/// Jitter buffer statistics
#[derive(Debug, Clone)]
pub struct BufferStats {
    pub state: BufferState,
    /// Current buffer level in milliseconds
    pub level_ms: f64,
    /// Target buffer level in milliseconds
    pub target_ms: f64,
    /// Number of packets currently buffered
    pub packet_count: usize,
    /// Total underruns since last reset
    pub underruns: u64,
    /// Total overruns since last reset
    pub overruns: u64,
    /// Total late packets dropped
    pub late_drops: u64,
}

/// Client-side jitter buffer
pub struct JitterBuffer {
    /// Packets sorted by timestamp
    packets: BTreeMap<u64, AudioPacket>,
    /// Target buffer level in nanoseconds
    target_ns: u64,
    /// Maximum buffer size in nanoseconds
    max_ns: u64,
    /// Underrun threshold in nanoseconds
    underrun_threshold_ns: u64,
    /// Chunk duration in nanoseconds (for level calculation)
    chunk_duration_ns: u64,
    /// Statistics
    underruns: u64,
    overruns: u64,
    late_drops: u64,
    /// Current state
    state: BufferState,
    /// Last played timestamp (for ordering)
    last_played_timestamp: Option<u64>,
}

impl JitterBuffer {
    /// Create a new jitter buffer
    ///
    /// `target_ms`: target buffer level in milliseconds (e.g., 150)
    /// `max_ms`: maximum buffer capacity in milliseconds (e.g., 500)
    /// `chunk_duration_ms`: duration of each chunk in milliseconds (e.g., 20)
    pub fn new(target_ms: u64, max_ms: u64, chunk_duration_ms: u64) -> Self {
        Self {
            packets: BTreeMap::new(),
            target_ns: target_ms * 1_000_000,
            max_ns: max_ms * 1_000_000,
            underrun_threshold_ns: 40 * 1_000_000, // 40ms
            chunk_duration_ns: chunk_duration_ms * 1_000_000,
            underruns: 0,
            overruns: 0,
            late_drops: 0,
            state: BufferState::Filling,
            last_played_timestamp: None,
        }
    }

    /// Push a packet into the buffer
    pub fn push(&mut self, packet: AudioPacket) {
        // Check if this packet is late (already played past this timestamp)
        if let Some(last_ts) = self.last_played_timestamp {
            if last_ts.saturating_sub(packet.timestamp) > STREAM_RESTART_GAP_NS {
                // Far too old to be a straggler: the host restarted its
                // stream or its clock was set back. Start over from here.
                debug!(ts = packet.timestamp, "Timeline restarted, resetting buffer");
                self.clear();
            } else if packet.timestamp <= last_ts {
                self.late_drops += 1;
                warn!(
                    seq = packet.sequence,
                    ts = packet.timestamp,
                    "Dropping late packet"
                );
                return;
            }
        }

        self.packets.insert(packet.timestamp, packet);

        // Check for overrun
        self.trim_if_overrun();
        self.update_state();
    }

    /// Pop the next packet for playback (lowest timestamp)
    pub fn pop(&mut self) -> Option<AudioPacket> {
        let key = *self.packets.keys().next()?;
        let packet = self.packets.remove(&key);

        if let Some(ref p) = packet {
            self.last_played_timestamp = Some(p.timestamp);
        }

        self.update_state();
        packet
    }

    /// Peek at the next packet's timestamp without removing it
    pub fn peek_timestamp(&self) -> Option<u64> {
        self.packets.keys().next().copied()
    }

    /// Check if the buffer has reached its target level and is ready for playback
    pub fn is_ready(&self) -> bool {
        self.level_ns() >= self.target_ns
    }

    /// Current buffer level in nanoseconds
    pub fn level_ns(&self) -> u64 {
        self.packets.len() as u64 * self.chunk_duration_ns
    }

    /// Current buffer level in milliseconds
    pub fn level_ms(&self) -> f64 {
        self.level_ns() as f64 / 1_000_000.0
    }

    /// Get current buffer state
    pub fn state(&self) -> BufferState {
        self.state
    }

    /// Record a packet that was popped but came too late to be played
    pub fn record_late_drop(&mut self) {
        self.late_drops += 1;
    }

    /// Record an underrun event
    pub fn record_underrun(&mut self) {
        self.underruns += 1;
        warn!(total = self.underruns, "Buffer underrun");
    }

    /// Get buffer statistics
    pub fn stats(&self) -> BufferStats {
        BufferStats {
            state: self.state,
            level_ms: self.level_ms(),
            target_ms: self.target_ns as f64 / 1_000_000.0,
            packet_count: self.packets.len(),
            underruns: self.underruns,
            overruns: self.overruns,
            late_drops: self.late_drops,
        }
    }

    /// Clear all buffered packets
    pub fn clear(&mut self) {
        self.packets.clear();
        self.last_played_timestamp = None;
        self.state = BufferState::Filling;
    }

    fn trim_if_overrun(&mut self) {
        while self.level_ns() > self.max_ns {
            // Remove oldest packet
            if let Some((&key, _)) = self.packets.iter().next() {
                self.packets.remove(&key);
                self.overruns += 1;
                debug!("Buffer overrun: dropped oldest packet");
            } else {
                break;
            }
        }
    }

    fn update_state(&mut self) {
        let level = self.level_ns();
        self.state = if self.packets.is_empty() || level < self.underrun_threshold_ns {
            if self.last_played_timestamp.is_some() {
                BufferState::Low
            } else {
                BufferState::Filling
            }
        } else if level >= self.target_ns {
            BufferState::Normal
        } else {
            BufferState::Filling
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_packet(seq: u32, timestamp: u64) -> AudioPacket {
        AudioPacket {
            stream_id: 1,
            sequence: seq,
            timestamp,
            samples: vec![0.0f32; 1920],
        }
    }

    #[test]
    fn test_push_pop_order() {
        let mut buf = JitterBuffer::new(150, 500, 20);

        // Push out of order
        buf.push(make_packet(2, 40_000_000));
        buf.push(make_packet(0, 0));
        buf.push(make_packet(1, 20_000_000));

        // Pop should come out in timestamp order
        assert_eq!(buf.pop().unwrap().sequence, 0);
        assert_eq!(buf.pop().unwrap().sequence, 1);
        assert_eq!(buf.pop().unwrap().sequence, 2);
        assert!(buf.pop().is_none());
    }

    #[test]
    fn test_ready_detection() {
        let mut buf = JitterBuffer::new(100, 500, 20);

        // Need 100ms / 20ms = 5 packets to be ready
        for i in 0..4 {
            buf.push(make_packet(i, i as u64 * 20_000_000));
        }
        assert!(!buf.is_ready());

        buf.push(make_packet(4, 80_000_000));
        assert!(buf.is_ready());
    }

    #[test]
    fn test_late_packet_dropped() {
        let mut buf = JitterBuffer::new(100, 500, 20);

        buf.push(make_packet(0, 0));
        buf.push(make_packet(1, 20_000_000));
        buf.pop(); // plays seq 0 at timestamp 0

        // Push a packet with timestamp <= last played
        buf.push(make_packet(99, 0));

        let stats = buf.stats();
        assert_eq!(stats.late_drops, 1);
    }

    #[test]
    fn test_timeline_restart_is_accepted() {
        let mut buf = JitterBuffer::new(100, 500, 20);

        // Play something far along the timeline...
        buf.push(make_packet(500, 3_600_000_000_000));
        buf.pop();

        // ...then the host starts over from an earlier time.
        buf.push(make_packet(0, 1_000_000_000));

        let stats = buf.stats();
        assert_eq!(stats.late_drops, 0);
        assert_eq!(stats.packet_count, 1);
        assert_eq!(buf.pop().unwrap().sequence, 0);
    }

    #[test]
    fn test_overrun_trimming() {
        // max = 100ms, chunk = 20ms → max 5 packets
        let mut buf = JitterBuffer::new(60, 100, 20);

        for i in 0..10u32 {
            buf.push(make_packet(i, i as u64 * 20_000_000));
        }

        // Should have trimmed to ~5 packets
        assert!(buf.stats().packet_count <= 5);
        assert!(buf.stats().overruns > 0);
    }

    #[test]
    fn test_level_calculation() {
        let mut buf = JitterBuffer::new(150, 500, 20);

        buf.push(make_packet(0, 0));
        assert!((buf.level_ms() - 20.0).abs() < 0.01);

        buf.push(make_packet(1, 20_000_000));
        assert!((buf.level_ms() - 40.0).abs() < 0.01);
    }
}
