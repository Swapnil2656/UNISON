//! End-to-end synchronization test, without audio hardware.
//!
//! A host pipeline and a client pipeline run over a real local TCP
//! connection. The client is given a clock that disagrees with the host's by
//! a known amount, as two different computers would. The test records the
//! true moment each side hands every packet to its player and checks that
//! both do so at the packet's timestamp, and therefore at the same time.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use syncspeaker_audio::{new_sample_buffer, SharedSampleBuffer};
use syncspeaker_engine::{ClientPipeline, HostPipeline, LocalClock};
use syncspeaker_network::{StreamClient, StreamServer};
use syncspeaker_protocol::{self as proto, AudioPacket};

const CODE: &str = "48213";
const MS: i64 = 1_000_000;

/// Stand-in for a sound card: empties the ring as fast as it fills and notes
/// the true time at which each packet's audio first showed up. Packet `n`
/// carries the constant sample value `n`, so it can be recognised.
fn watch(ring: SharedSampleBuffer, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<BTreeMap<u32, u64>> {
    std::thread::spawn(move || {
        let mut first_seen = BTreeMap::new();
        while !stop.load(Ordering::Relaxed) {
            let now = proto::now_ns();
            for sample in ring.lock().unwrap().drain(..) {
                if sample != 0.0 {
                    first_seen.entry(sample as u32).or_insert(now);
                }
            }
            std::thread::sleep(Duration::from_micros(250));
        }
        first_seen
    })
}

struct Run {
    /// packet number -> its playback timestamp (host clock = true time)
    timestamps: BTreeMap<u32, u64>,
    host: BTreeMap<u32, u64>,
    client: BTreeMap<u32, u64>,
}

/// Stream `seconds` of audio from a host to a client whose clock reads
/// `client_clock_skew_ns` more than the host's.
async fn run(client_clock_skew_ns: i64, trim_ms: i64, seconds: u64) -> Run {
    let server = Arc::new(StreamServer::new(Some(0), CODE));
    let port = server.start().await.unwrap().port();

    let host_ring = new_sample_buffer();
    let client_ring = new_sample_buffer();
    let stop = Arc::new(AtomicBool::new(false));
    let host_watch = watch(host_ring.clone(), stop.clone());
    let client_watch = watch(client_ring.clone(), stop.clone());

    let (packet_tx, packet_rx) = tokio::sync::mpsc::unbounded_channel();
    let _host = HostPipeline::start(server.clone(), packet_rx, Some(host_ring));

    let conn = StreamClient::new("Other Computer".into())
        .connect("127.0.0.1", port, CODE)
        .await
        .expect("client joins");
    let client = ClientPipeline::start(conn, client_ring, LocalClock::skewed(client_clock_skew_ns));
    client.set_trim_ms(trim_ms);

    // The audio source: one 20 ms packet every 20 ms, each stamped to play
    // 500 ms after it was "captured", exactly like live capture does.
    let mut timestamps = BTreeMap::new();
    let start = proto::now_ns();
    let mut tick = tokio::time::interval(Duration::from_millis(proto::CHUNK_DURATION_MS as u64));
    for n in 1..=(seconds * 50) as u32 {
        tick.tick().await;
        let timestamp = start
            + proto::PLAYOUT_DELAY_MS * 1_000_000
            + (n as u64 - 1) * proto::CHUNK_DURATION_NS;
        timestamps.insert(n, timestamp);
        packet_tx
            .send(AudioPacket {
                stream_id: 1,
                sequence: n,
                timestamp,
                samples: vec![n as f32; proto::SAMPLES_PER_CHUNK],
            })
            .unwrap();
    }

    // Let the last packets come due, then stop watching.
    tokio::time::sleep(Duration::from_millis(proto::PLAYOUT_DELAY_MS + 200)).await;
    let snapshot = client.snapshot();
    assert!(snapshot.connected);
    assert!(snapshot.ready, "client never synchronized: {snapshot:?}");
    assert!(
        (snapshot.offset_ms + client_clock_skew_ns as f64 / 1e6).abs() < 2.0,
        "measured offset {} ms for a clock skew of {} ms",
        snapshot.offset_ms,
        client_clock_skew_ns / MS
    );

    stop.store(true, Ordering::Relaxed);
    Run {
        timestamps,
        host: host_watch.join().unwrap(),
        client: client_watch.join().unwrap(),
    }
}

/// Worst error, in ms, between when packets were played and `expected(n)`.
fn worst_error(played: &BTreeMap<u32, u64>, expected: impl Fn(u32) -> i64) -> f64 {
    played
        .iter()
        .map(|(n, at)| (*at as i64 - expected(*n)).abs() as f64 / 1e6)
        .fold(0.0, f64::max)
}

/// Everything played on both sides must have been played on schedule.
/// The tolerance covers the 2 ms scheduler tick plus thread scheduling noise
/// on a busy machine; a wrong clock mapping is off by far more than this.
const TOLERANCE_MS: f64 = 15.0;

fn assert_in_sync(run: &Run, client_shift_ms: i64, label: &str) {
    let on_time = |n: u32| run.timestamps[&n] as i64;
    let shifted = |n: u32| run.timestamps[&n] as i64 + client_shift_ms * MS;

    let total = run.timestamps.len();
    assert!(
        run.host.len() >= total - 1,
        "{label}: host played {} of {total} packets",
        run.host.len()
    );
    // The client spends its first half second measuring the clock offset;
    // packets that came due before that are skipped, not played late.
    assert!(
        run.client.len() >= total - 60,
        "{label}: client played only {} of {total} packets",
        run.client.len()
    );

    let host_error = worst_error(&run.host, on_time);
    let client_error = worst_error(&run.client, shifted);
    assert!(host_error < TOLERANCE_MS, "{label}: host off schedule by {host_error:.1} ms");
    assert!(client_error < TOLERANCE_MS, "{label}: client off schedule by {client_error:.1} ms");

    // The point of it all: the same packet, heard at the same moment on both.
    let apart = run
        .client
        .iter()
        .filter_map(|(n, client_at)| run.host.get(n).map(|host_at| *client_at as i64 - *host_at as i64))
        .map(|d| (d - client_shift_ms * MS).abs() as f64 / 1e6)
        .fold(0.0, f64::max);
    assert!(apart < TOLERANCE_MS, "{label}: host and client {apart:.1} ms apart");
    println!("{label}: host ±{host_error:.1} ms, client ±{client_error:.1} ms, apart ≤{apart:.1} ms, client played {}/{total}", run.client.len());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clocks_that_agree_play_together() {
    let run = run(0, 0, 3).await;
    assert_in_sync(&run, 0, "same clock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_clock_ahead_of_host_still_plays_together() {
    let run = run(3_700 * MS, 0, 3).await;
    assert_in_sync(&run, 0, "client clock 3.7 s ahead");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_clock_behind_host_still_plays_together() {
    let run = run(-1_300 * MS, 0, 3).await;
    assert_in_sync(&run, 0, "client clock 1.3 s behind");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn small_clock_difference_is_not_doubled() {
    // The original bug applied the offset with the wrong sign, which turned
    // a 40 ms clock difference into an 80 ms echo.
    let run = run(40 * MS, 0, 3).await;
    assert_in_sync(&run, 0, "client clock 40 ms ahead");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn manual_trim_shifts_the_client_by_exactly_that_much() {
    let run = run(900 * MS, 80, 3).await;
    assert_in_sync(&run, 80, "trim +80 ms");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_reports_when_the_host_goes_away() {
    let server = Arc::new(StreamServer::new(Some(0), CODE));
    let port = server.start().await.unwrap().port();
    let conn = StreamClient::new("Other Computer".into())
        .connect("127.0.0.1", port, CODE)
        .await
        .unwrap();
    let client = ClientPipeline::start(conn, new_sample_buffer(), LocalClock::system());
    assert!(client.is_connected());

    server.stop();
    for _ in 0..200 {
        if !client.is_connected() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let snapshot = client.snapshot();
    assert!(!snapshot.connected);
    assert!(!snapshot.ready);
}
