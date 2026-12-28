//! Acoustic room calibration using the host's default microphone and a short
//! reference test tone played by a target speaker.
//!
//! Opens the microphone ONLY for the ~1.1 second measurement window and
//! releases it immediately afterward.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use syncspeaker_audio::{estimate_delay_ms, generate_chirp};
use syncspeaker_protocol::{Message, TestTone};
use uuid::Uuid;

use crate::commands::{lock_session, Session};

#[derive(Debug, Clone, Serialize)]
pub struct AcousticAlignResult {
    pub client_id: String,
    pub delay_ms: f32,
    pub confidence: f32,
    pub applied: bool,
    pub message: String,
}

/// Measure acoustic arrival delay from `client_id` using the host's default
/// microphone and a short tone burst. Never blocks the UI thread.
#[tauri::command]
pub async fn acoustic_align_speaker(client_id: String) -> Result<AcousticAlignResult, String> {
    let target_uuid = Uuid::parse_str(client_id.trim())
        .map_err(|_| "Invalid speaker ID.".to_string())?;

    // Run blocking mic capture on tokio's blocking pool.
    tokio::task::spawn_blocking(move || run_measurement(target_uuid))
        .await
        .map_err(|e| format!("Calibration task failed: {e}"))?
}

fn run_measurement(target_uuid: Uuid) -> Result<AcousticAlignResult, String> {
    let host = cpal::default_host();
    let input_device = host
        .default_input_device()
        .ok_or_else(|| "No microphone found on this computer for acoustic calibration.".to_string())?;
    let config = input_device
        .default_input_config()
        .map_err(|e| format!("Could not read microphone format: {e}"))?;
    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;

    let recorded = Arc::new(Mutex::new(Vec::<f32>::with_capacity(sample_rate as usize * 2)));
    let rec_buf = recorded.clone();

    let err_fn = |err| tracing::warn!("Acoustic calibration mic error: {err}");
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => input_device.build_input_stream(
            &config.into(),
            move |data: &[f32], _| append_mono(&rec_buf, data, channels, |s| *s),
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => input_device.build_input_stream(
            &config.into(),
            move |data: &[i16], _| append_mono(&rec_buf, data, channels, |s| *s as f32 / 32_768.0),
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => input_device.build_input_stream(
            &config.into(),
            move |data: &[u16], _| append_mono(&rec_buf, data, channels, |s| (*s as f32 - 32_768.0) / 32_768.0),
            err_fn,
            None,
        ),
        _ => return Err("Unsupported microphone sample format.".into()),
    }
    .map_err(|e| format!("Could not open microphone (check System Settings permission): {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Could not start microphone capture: {e}"))?;

    // Give the mic stream a moment to settle before sending the probe tone.
    std::thread::sleep(Duration::from_millis(80));
    recorded.lock().unwrap_or_else(|e| e.into_inner()).clear();

    // Trigger a short, clean 1000 Hz tone on the target speaker (compatible with all peers).
    let probe_ms = 120u32;
    let sent = {
        let guard = lock_session();
        match &*guard {
            Session::Host(host) => host.server.send_to(
                target_uuid,
                &Message::TestTone(TestTone {
                    frequency_hz: 1_000.0,
                    duration_ms: probe_ms,
                }),
            ),
            _ => return Err("Not hosting a session.".into()),
        }
    };
    if !sent {
        return Err("That speaker is no longer connected.".into());
    }

    // Record long enough to capture Wi-Fi transit + Bluetooth buffering + room travel.
    std::thread::sleep(Duration::from_millis(900));
    drop(stream); // Release microphone immediately!

    let samples = recorded.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // Reference probe matching the 1000 Hz tone (gentle chirp fallback avoided for compatibility).
    let reference = generate_chirp(sample_rate, probe_ms, 1_000.0, 1_000.0, 0.25);

    let Some(estimate) = estimate_delay_ms(&reference, &samples, sample_rate, 600) else {
        return Err("Not enough microphone audio captured. Check microphone permission.".into());
    };

    if estimate.confidence < 0.25 {
        return Ok(AcousticAlignResult {
            client_id: target_uuid.to_string(),
            delay_ms: 0.0,
            confidence: estimate.confidence,
            applied: false,
            message: format!(
                "Could not hear the test tone clearly (confidence {:.0}%). Turn up speaker volume or move closer to the mic.",
                estimate.confidence * 100.0
            ),
        });
    }

    let rounded = (estimate.delay_ms * 10.0).round() / 10.0;
    Ok(AcousticAlignResult {
        client_id: target_uuid.to_string(),
        delay_ms: rounded,
        confidence: estimate.confidence,
        applied: false,
        message: format!(
            "Measured {:.1} ms acoustic arrival (confidence {:.0}%).",
            rounded,
            estimate.confidence * 100.0
        ),
    })
}

fn append_mono<T>(
    target: &Arc<Mutex<Vec<f32>>>,
    data: &[T],
    channels: usize,
    convert: impl Fn(&T) -> f32,
) {
    let ch = channels.max(1);
    let mut out = target.lock().unwrap_or_else(|e| e.into_inner());
    for frame in data.chunks_exact(ch) {
        let sum: f32 = frame.iter().map(&convert).sum();
        out.push(sum / ch as f32);
    }
}
