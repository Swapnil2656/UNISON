//! Playing a WAV file into a session: pacing, transport and looping.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use hound::{SampleFormat, WavSpec, WavWriter};
use syncspeaker_engine::FilePlayer;
use syncspeaker_protocol::{self as proto, AudioPacket};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

const DELAY_NS: u64 = 300_000_000;

/// A 48 kHz stereo WAV whose left channel ramps from 0 to 0.5 over `ms`
fn ramp_file(name: &str, ms: u32) -> PathBuf {
    let path = std::env::temp_dir().join(format!("syncspeaker-player-{}-{name}.wav", std::process::id()));
    let spec = WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: 32, sample_format: SampleFormat::Float };
    let mut w = WavWriter::create(&path, spec).unwrap();
    let frames = 48 * ms;
    for n in 0..frames {
        let v = 0.5 * n as f32 / frames as f32;
        w.write_sample(v).unwrap();
        w.write_sample(-v).unwrap();
    }
    w.finalize().unwrap();
    path
}

fn drain(rx: &mut UnboundedReceiver<AudioPacket>) -> Vec<AudioPacket> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_plays_in_real_time_and_stops_at_the_end() {
    let path = ramp_file("realtime", 400);
    let (tx, mut rx) = unbounded_channel();
    let started = proto::now_ns();
    let player = FilePlayer::start(&path, tx, DELAY_NS, true).unwrap();

    tokio::time::sleep(Duration::from_millis(200)).await;
    let early = drain(&mut rx);
    // Real time: about 200 ms of the file has gone out, not all of it.
    assert!((8..=13).contains(&early.len()), "{} packets in 200 ms", early.len());

    tokio::time::sleep(Duration::from_millis(400)).await;
    let mut all = early;
    all.extend(drain(&mut rx));
    assert_eq!(all.len(), 20, "a 400 ms file is 20 packets");

    // Consecutive, 20 ms apart, the first due the playout delay after starting.
    for pair in all.windows(2) {
        assert_eq!(pair[1].timestamp - pair[0].timestamp, proto::CHUNK_DURATION_NS);
        assert_eq!(pair[1].sequence, pair[0].sequence + 1);
    }
    let first_due = all[0].timestamp as i64 - (started + DELAY_NS) as i64;
    assert!(first_due.abs() < 20_000_000, "first packet due {first_due} ns off");

    let transport = player.transport();
    assert!(!transport.playing, "stops by itself at the end");
    assert_eq!(transport.duration_ms, 400);
    let _ = std::fs::remove_file(path);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn looping_continues_the_timeline_without_a_gap() {
    let path = ramp_file("loop", 100);
    let (tx, mut rx) = unbounded_channel();
    let player = FilePlayer::start(&path, tx, DELAY_NS, true).unwrap();
    player.set_loop(true);

    tokio::time::sleep(Duration::from_millis(500)).await;
    let packets = drain(&mut rx);
    assert!(packets.len() >= 20, "only {} packets in 500 ms of a looping 100 ms file", packets.len());
    for pair in packets.windows(2) {
        assert_eq!(pair[1].timestamp - pair[0].timestamp, proto::CHUNK_DURATION_NS);
    }
    // The ramp starts again every 5 packets.
    assert!(packets[5].samples[0].abs() < 1e-6, "{}", packets[5].samples[0]);
    assert!(player.transport().playing);
    let _ = std::fs::remove_file(path);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pause_resume_seek_and_stop() {
    let path = ramp_file("transport", 2000);
    let (tx, mut rx) = unbounded_channel();
    let player = FilePlayer::start(&path, tx, DELAY_NS, false).unwrap();

    // Created paused: nothing goes out.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(drain(&mut rx).is_empty());

    player.play();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut before_pause = drain(&mut rx);
    assert!(!before_pause.is_empty());
    assert!(player.pause());
    // Anything sent between that drain and the pause was sent while playing.
    before_pause.extend(drain(&mut rx));
    let position = player.transport().position_ms;
    assert!((150..=260).contains(&position), "{position}");

    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(drain(&mut rx).is_empty(), "nothing is sent while paused");
    assert_eq!(player.transport().position_ms, position, "the position is kept");

    // Resuming starts a fresh timeline, due one playout delay from now.
    let resumed_at = proto::now_ns();
    player.play();
    tokio::time::sleep(Duration::from_millis(60)).await;
    let resumed = drain(&mut rx);
    assert!(!resumed.is_empty());
    let due = resumed[0].timestamp as i64 - (resumed_at + DELAY_NS) as i64;
    assert!(due.abs() < 20_000_000, "{due}");
    assert!(resumed[0].timestamp > before_pause.last().unwrap().timestamp);

    // Seeking to 1.5 s: the next chunk is from there (ramp at 0.375).
    player.seek(1500).unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    let after_seek = loop {
        let got = drain(&mut rx);
        if let Some(p) = got.into_iter().find(|p| p.samples[0] > 0.3) {
            break p;
        }
        assert!(Instant::now() < deadline, "no chunk from after the seek");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert!((after_seek.samples[0] - 0.375).abs() < 0.01, "{}", after_seek.samples[0]);

    player.stop();
    let stopped = player.transport();
    assert!(!stopped.playing);
    assert_eq!(stopped.position_ms, 0);
    let _ = std::fs::remove_file(path);
}
