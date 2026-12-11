//! Playing a WAV file into a session: pacing, transport and looping.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use hound::{SampleFormat, WavSpec, WavWriter};
use syncspeaker_engine::{FilePlayer, HostInput};
use syncspeaker_protocol::{self as proto, AudioPacket, Message};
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

/// Everything sent so far, chunks and timeline jumps
fn drain_all(rx: &mut UnboundedReceiver<HostInput>) -> Vec<HostInput> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

/// The chunks sent so far
fn drain(rx: &mut UnboundedReceiver<HostInput>) -> Vec<AudioPacket> {
    drain_all(rx)
        .into_iter()
        .filter_map(|input| match input {
            HostInput::Audio(packet) => Some(packet),
            HostInput::Flush(_) => None,
        })
        .collect()
}

fn is_flush(input: &HostInput, expected: fn(&Message) -> bool) -> bool {
    matches!(input, HostInput::Flush(message) if expected(message))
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
    let position = player.transport().position_ms;
    assert!((150..=260).contains(&position), "{position}");
    // Anything sent between that drain and the pause was sent while playing,
    // and the pause comes after all of it.
    let mut paused = drain_all(&mut rx);
    let last = paused.pop();
    assert!(last.is_some_and(|i| is_flush(&i, |m| matches!(m, Message::Pause))), "pause is sent last");
    before_pause.extend(paused.into_iter().map(|i| match i {
        HostInput::Audio(packet) => packet,
        other => panic!("only chunks before the pause, got {other:?}"),
    }));
    assert!(!player.pause(), "already paused");

    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(drain_all(&mut rx).is_empty(), "nothing is sent while paused");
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

    // Seeking to 1.5 s: the seek goes out after the old chunks, and the
    // next chunk is from there (ramp at 0.375).
    player.seek(1500).unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut sent = Vec::new();
    let after_seek = loop {
        sent.extend(drain_all(&mut rx));
        let seek_at = sent
            .iter()
            .position(|i| is_flush(i, |m| matches!(m, Message::Seek(s) if s.position == 1_500_000_000)))
            .expect("the seek is sent at once");
        assert!(
            sent[..seek_at].iter().all(|i| matches!(i, HostInput::Audio(p) if p.samples[0] < 0.3)),
            "only old chunks before the seek"
        );
        if let Some(HostInput::Audio(p)) = sent.get(seek_at + 1) {
            break p.clone();
        }
        assert!(Instant::now() < deadline, "no chunk from after the seek");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert!((after_seek.samples[0] - 0.375).abs() < 0.01, "{}", after_seek.samples[0]);

    player.stop();
    let stopped = player.transport();
    assert!(!stopped.playing);
    assert_eq!(stopped.position_ms, 0);
    let last = drain_all(&mut rx).pop();
    assert!(last.is_some_and(|i| is_flush(&i, |m| matches!(m, Message::Stop))), "stop is sent last");
    let _ = std::fs::remove_file(path);
}
