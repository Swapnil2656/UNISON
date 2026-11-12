//! Audio chunker
//!
//! Splits decoded PCM audio into fixed-size timestamped chunks
//! suitable for network streaming.

use syncspeaker_protocol::{AudioPacket, FRAMES_PER_CHUNK};
use crate::DecodedAudio;

/// Split decoded audio into timestamped chunks
///
/// Each chunk is 20ms of audio (960 frames at 48kHz).
/// Timestamps are in nanoseconds relative to the stream start.
pub fn chunk_audio(audio: &DecodedAudio, stream_id: u32, start_time_ns: u64) -> Vec<AudioPacket> {
    let channels = audio.channels as usize;
    let samples_per_chunk = FRAMES_PER_CHUNK * channels;
    let chunk_duration_ns: u64 = (FRAMES_PER_CHUNK as u64 * 1_000_000_000) / audio.sample_rate as u64;

    let mut packets = Vec::new();
    let mut offset = 0usize;
    let mut sequence: u32 = 0;

    while offset + samples_per_chunk <= audio.samples.len() {
        let chunk_samples = audio.samples[offset..offset + samples_per_chunk].to_vec();
        let timestamp = start_time_ns + (sequence as u64 * chunk_duration_ns);

        packets.push(AudioPacket {
            stream_id,
            sequence,
            timestamp,
            samples: chunk_samples,
        });

        offset += samples_per_chunk;
        sequence += 1;
    }

    // Handle remaining samples (pad with silence)
    if offset < audio.samples.len() {
        let remaining = &audio.samples[offset..];
        let mut chunk_samples = vec![0.0f32; samples_per_chunk];
        chunk_samples[..remaining.len()].copy_from_slice(remaining);
        let timestamp = start_time_ns + (sequence as u64 * chunk_duration_ns);

        packets.push(AudioPacket {
            stream_id,
            sequence,
            timestamp,
            samples: chunk_samples,
        });
    }

    packets
}

#[cfg(test)]
mod tests {
    use super::*;
    use syncspeaker_protocol::SAMPLES_PER_CHUNK;

    #[test]
    fn test_chunk_exact() {
        let audio = DecodedAudio {
            samples: vec![0.5f32; SAMPLES_PER_CHUNK * 3], // exactly 3 chunks
            sample_rate: 48000,
            channels: 2,
            total_frames: (FRAMES_PER_CHUNK * 3) as u64,
        };

        let packets = chunk_audio(&audio, 1, 0);
        assert_eq!(packets.len(), 3);
        assert_eq!(packets[0].sequence, 0);
        assert_eq!(packets[1].sequence, 1);
        assert_eq!(packets[2].sequence, 2);
        assert_eq!(packets[0].timestamp, 0);
        // 20ms = 20_000_000 ns
        assert_eq!(packets[1].timestamp, 20_000_000);
    }

    #[test]
    fn test_chunk_with_remainder() {
        // 2.5 chunks worth of data
        let total_samples = SAMPLES_PER_CHUNK * 2 + SAMPLES_PER_CHUNK / 2;
        let audio = DecodedAudio {
            samples: vec![0.5f32; total_samples],
            sample_rate: 48000,
            channels: 2,
            total_frames: (total_samples / 2) as u64,
        };

        let packets = chunk_audio(&audio, 1, 0);
        assert_eq!(packets.len(), 3); // 2 full + 1 padded
        assert_eq!(packets[2].samples.len(), SAMPLES_PER_CHUNK);
    }

    #[test]
    fn test_timestamps_monotonic() {
        let audio = DecodedAudio {
            samples: vec![0.0f32; SAMPLES_PER_CHUNK * 10],
            sample_rate: 48000,
            channels: 2,
            total_frames: (FRAMES_PER_CHUNK * 10) as u64,
        };

        let packets = chunk_audio(&audio, 1, 0);
        for i in 1..packets.len() {
            assert!(packets[i].timestamp > packets[i - 1].timestamp);
        }
    }
}
