//! Playout scheduling
//!
//! Moves packets from the jitter buffer into the player's ring buffer at the
//! moment their timestamp comes due on the local clock. The host and every
//! client run the same logic, which is what makes them play together.

use std::collections::VecDeque;

use crate::{JitterBuffer, TARGET_RING_MS};

/// A packet this far past its play time is discarded instead of played:
/// playing it would leave this device permanently behind the others.
pub const MAX_LATE_NS: u64 = 60_000_000;

/// The ring buffer should hover around `TARGET_RING_MS`. If it ever grows
/// past this (output device stalled), the excess is thrown away.
const MAX_RING_MS: usize = 250;

/// What one scheduling pass did
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseOutcome {
    /// Packets handed to the player
    pub released: usize,
    /// Packets discarded because they arrived too late to play in time
    pub dropped_late: usize,
}

/// Hand every packet that is due at `now_ns` (local clock) to the player.
///
/// `host_to_local` converts a packet's host timestamp to local time: the
/// identity on the host, the clock-sync mapping on a client. `shape` may
/// change each packet's samples just before they are queued for playback
/// (per-speaker volume, channels and so on), so changes are heard at once.
pub fn release_due(
    jitter: &mut JitterBuffer,
    ring: &mut VecDeque<f32>,
    now_ns: u64,
    sample_rate: u32,
    channels: u16,
    host_to_local: impl Fn(u64) -> u64,
    mut shape: impl FnMut(&mut [f32]),
) -> ReleaseOutcome {
    let samples_per_ms = sample_rate as usize * channels as usize / 1000;
    let mut outcome = ReleaseOutcome::default();

    while let Some(timestamp) = jitter.peek_timestamp() {
        let due = host_to_local(timestamp);
        if now_ns < due {
            break;
        }
        let Some(mut packet) = jitter.pop() else { break };

        let late_ns = now_ns - due;
        if late_ns > MAX_LATE_NS {
            jitter.record_late_drop();
            outcome.dropped_late += 1;
            continue;
        }

        if ring.is_empty() {
            // Starting up, or recovering from a gap. The player keeps
            // `TARGET_RING_MS` of audio queued, so in steady state a sample
            // is heard that long after it enters the ring. Queue the same
            // amount of silence ahead of this packet so it is heard on
            // schedule straight away rather than early.
            let late_ms = (late_ns / 1_000_000) as usize;
            let lead_ms = TARGET_RING_MS.saturating_sub(late_ms);
            let lead_samples = lead_ms * samples_per_ms / channels as usize * channels as usize;
            ring.extend(std::iter::repeat(0.0).take(lead_samples));
        }

        shape(&mut packet.samples);
        ring.extend(packet.samples.iter());
        outcome.released += 1;
    }

    let max_samples = MAX_RING_MS * samples_per_ms;
    if ring.len() > max_samples {
        let target_samples = TARGET_RING_MS * samples_per_ms;
        let excess = (ring.len() - target_samples) / channels as usize * channels as usize;
        ring.drain(..excess);
    }

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use syncspeaker_protocol::{AudioPacket, CHUNK_DURATION_NS, SAMPLES_PER_CHUNK};

    const MS: u64 = 1_000_000;
    const T0: u64 = 10_000 * MS;
    const TARGET_SAMPLES: usize = TARGET_RING_MS * 96; // 48 kHz stereo

    fn packet(n: u64) -> AudioPacket {
        AudioPacket {
            stream_id: 1,
            sequence: n as u32,
            timestamp: T0 + n * CHUNK_DURATION_NS,
            samples: vec![n as f32 + 1.0; SAMPLES_PER_CHUNK],
        }
    }

    fn buffer_with(packets: impl IntoIterator<Item = u64>) -> JitterBuffer {
        let mut jb = JitterBuffer::new(0, 5000, 20);
        for n in packets {
            jb.push(packet(n));
        }
        jb
    }

    fn release(jb: &mut JitterBuffer, ring: &mut VecDeque<f32>, now: u64) -> ReleaseOutcome {
        release_due(jb, ring, now, 48_000, 2, |ts| ts, |_| {})
    }

    #[test]
    fn nothing_is_released_before_its_time() {
        let mut jb = buffer_with(0..3);
        let mut ring = VecDeque::new();
        assert_eq!(release(&mut jb, &mut ring, T0 - 1), ReleaseOutcome::default());
        assert!(ring.is_empty());
        assert_eq!(jb.stats().packet_count, 3);
    }

    #[test]
    fn packets_are_released_exactly_when_due() {
        let mut jb = buffer_with(0..3);
        let mut ring = VecDeque::new();

        assert_eq!(release(&mut jb, &mut ring, T0).released, 1);
        assert_eq!(release(&mut jb, &mut ring, T0 + 19 * MS).released, 0);
        assert_eq!(release(&mut jb, &mut ring, T0 + 20 * MS).released, 1);
        assert_eq!(jb.stats().packet_count, 1);
    }

    #[test]
    fn first_packet_is_preceded_by_the_target_amount_of_silence() {
        let mut jb = buffer_with(0..1);
        let mut ring = VecDeque::new();
        release(&mut jb, &mut ring, T0);

        assert_eq!(ring.len(), TARGET_SAMPLES + SAMPLES_PER_CHUNK);
        assert!(ring.iter().take(TARGET_SAMPLES).all(|s| *s == 0.0));
        assert!(ring.iter().skip(TARGET_SAMPLES).all(|s| *s == 1.0));
    }

    #[test]
    fn a_slightly_late_first_packet_gets_less_lead_in() {
        let mut jb = buffer_with(0..1);
        let mut ring = VecDeque::new();
        release(&mut jb, &mut ring, T0 + 10 * MS);
        // 10 ms late, so only 30 of the 40 ms of lead-in remain.
        assert_eq!(ring.len(), (TARGET_RING_MS - 10) * 96 + SAMPLES_PER_CHUNK);
    }

    #[test]
    fn no_silence_is_inserted_while_audio_is_flowing() {
        let mut jb = buffer_with(0..2);
        let mut ring = VecDeque::new();
        release(&mut jb, &mut ring, T0);
        let after_first = ring.len();
        release(&mut jb, &mut ring, T0 + 20 * MS);
        assert_eq!(ring.len(), after_first + SAMPLES_PER_CHUNK);
    }

    #[test]
    fn hopelessly_late_packets_are_dropped_not_played() {
        // Packets 0..5 are due from T0 to T0+80ms. At T0+100ms the first two
        // are more than 60 ms late; the rest are still worth playing.
        let mut jb = buffer_with(0..5);
        let mut ring = VecDeque::new();
        let outcome = release(&mut jb, &mut ring, T0 + 100 * MS);

        assert_eq!(outcome, ReleaseOutcome { released: 3, dropped_late: 2 });
        assert_eq!(jb.stats().late_drops, 2);
        // The first audible sample belongs to packet 2.
        assert_eq!(ring.iter().copied().find(|s| *s != 0.0), Some(3.0));
    }

    #[test]
    fn client_clock_offset_shifts_the_release_time() {
        // Client clock is 250 ms behind the host: host time T0 is local T0-250ms.
        let to_local = |ts: u64| ts - 250 * MS;
        let mut jb = buffer_with(0..1);
        let mut ring = VecDeque::new();

        let early = release_due(&mut jb, &mut ring, T0 - 251 * MS, 48_000, 2, to_local, |_| {});
        assert_eq!(early.released, 0);
        let on_time = release_due(&mut jb, &mut ring, T0 - 250 * MS, 48_000, 2, to_local, |_| {});
        assert_eq!(on_time.released, 1);
    }

    #[test]
    fn released_samples_can_be_shaped() {
        let mut jb = buffer_with(0..1);
        let mut ring = VecDeque::new();
        release_due(&mut jb, &mut ring, T0, 48_000, 2, |ts| ts, |s| s.iter_mut().for_each(|x| *x *= -2.0));
        assert!(ring.iter().skip(TARGET_SAMPLES).all(|s| *s == -2.0));
    }

    #[test]
    fn runaway_ring_is_trimmed_back_to_target() {
        let mut jb = buffer_with(0..1);
        let mut ring: VecDeque<f32> = std::iter::repeat(9.0).take(300 * 96).collect();
        release(&mut jb, &mut ring, T0);
        assert_eq!(ring.len(), TARGET_SAMPLES);
        // What survives is the newest audio.
        assert_eq!(ring.back(), Some(&1.0));
    }
}
