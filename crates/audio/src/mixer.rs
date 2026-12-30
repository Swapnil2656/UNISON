//! Per-speaker processing: how one speaker plays the shared stream

use syncspeaker_protocol::{ChannelMode, SpeakerSettings};

/// Apply a speaker's settings to interleaved 48 kHz stereo samples, in place.
///
/// Order: pick the channels (stereo, left, right or mono sum), then balance,
/// then phase, then volume (zero when muted).
pub fn apply_speaker_settings(samples: &mut [f32], settings: &SpeakerSettings) {
    if *settings == SpeakerSettings::default() {
        return; // nothing to change
    }
    let gain = if settings.muted { 0.0 } else { settings.volume.clamp(0.0, 1.0) };
    let sign = if settings.phase_inverted { -1.0 } else { 1.0 };
    let balance = settings.balance.clamp(-1.0, 1.0);
    // Turning towards one side only lowers the other side.
    let left_gain = (1.0 - balance).min(1.0) * gain * sign;
    let right_gain = (1.0 + balance).min(1.0) * gain * sign;

    for frame in samples.as_chunks_mut::<2>().0 {
        let (l, r) = (frame[0], frame[1]);
        let (l, r) = match settings.channel_mode {
            ChannelMode::Stereo => (l, r),
            ChannelMode::Left => (l, l),
            ChannelMode::Right => (r, r),
            ChannelMode::Mono => {
                let m = (l + r) * 0.5;
                (m, m)
            }
        };
        frame[0] = l * left_gain;
        frame[1] = r * right_gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(settings: SpeakerSettings, l: f32, r: f32) -> (f32, f32) {
        let mut samples = [l, r];
        apply_speaker_settings(&mut samples, &settings);
        (samples[0], samples[1])
    }

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
    }

    #[test]
    fn default_settings_leave_the_audio_alone() {
        assert_eq!(frame(SpeakerSettings::default(), 0.3, -0.7), (0.3, -0.7));
    }

    #[test]
    fn channel_modes() {
        let with = |mode| SpeakerSettings { channel_mode: mode, ..Default::default() };
        assert!(close(frame(with(ChannelMode::Left), 0.4, 0.8), (0.4, 0.4)));
        assert!(close(frame(with(ChannelMode::Right), 0.4, 0.8), (0.8, 0.8)));
        assert!(close(frame(with(ChannelMode::Mono), 0.4, 0.8), (0.6, 0.6)));
    }

    #[test]
    fn balance_lowers_the_other_side_only() {
        let at = |balance| SpeakerSettings { balance, ..Default::default() };
        assert!(close(frame(at(1.0), 0.5, 0.5), (0.0, 0.5)));
        assert!(close(frame(at(-1.0), 0.5, 0.5), (0.5, 0.0)));
        assert!(close(frame(at(0.5), 0.5, 0.5), (0.25, 0.5)));
        assert!(close(frame(at(7.0), 0.5, 0.5), (0.0, 0.5))); // clamped
    }

    #[test]
    fn phase_volume_and_mute() {
        let inverted = SpeakerSettings { phase_inverted: true, ..Default::default() };
        assert!(close(frame(inverted, 0.5, -0.25), (-0.5, 0.25)));

        let half = SpeakerSettings { volume: 0.5, ..Default::default() };
        assert!(close(frame(half, 0.8, -0.4), (0.4, -0.2)));

        let muted = SpeakerSettings { muted: true, volume: 1.0, ..Default::default() };
        assert!(close(frame(muted, 0.8, -0.4), (0.0, 0.0)));
    }

    #[test]
    fn everything_combined_in_order() {
        // Mono sum, panned half right, inverted, at 50 %
        let settings = SpeakerSettings {
            volume: 0.5,
            muted: false,
            channel_mode: ChannelMode::Mono,
            delay_ms: 0.0,
            phase_inverted: true,
            balance: 0.5,
        };
        // mono = 0.6; left = 0.6 * 0.5 * 0.5 * -1, right = 0.6 * 1.0 * 0.5 * -1
        assert!(close(frame(settings, 0.4, 0.8), (-0.15, -0.3)));
    }
}
