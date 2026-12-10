//! End-to-end synchronization test, without audio hardware.
//!
//! A host pipeline and one or more client pipelines run over real local TCP
//! connections. Each client is given a clock that disagrees with the host's
//! by a known amount, as different computers would. The test records the
//! true moment each device hands every packet to its player and checks that
//! all of them do so at the packet's timestamp, and therefore together.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use syncspeaker_audio::{new_sample_buffer, PlayerHandle, SharedSampleBuffer};
use syncspeaker_engine::{ClientPipeline, HostPipeline, LocalClock};
use syncspeaker_network::{StreamClient, StreamServer};
use syncspeaker_protocol::{self as proto, AudioPacket};

const CODE: &str = "48213";
const MS: i64 = 1_000_000;

/// packet number -> true time (system clock, ns) its audio reached the player
type Played = BTreeMap<u32, u64>;

/// Stand-in for a sound card: empties the ring as fast as it fills and notes
/// the true time at which each packet's audio first showed up. Packet `n`
/// carries the constant sample value `n`, so it can be recognised.
fn watch(ring: SharedSampleBuffer, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<Played> {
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

/// One simulated computer that joins the session
#[derive(Clone, Copy)]
struct Speaker {
    /// How much more its clock reads than the host's
    clock_skew_ns: i64,
    /// Its manual timing adjustment
    trim_ms: i64,
}

fn speaker(clock_skew_ms: i64) -> Speaker {
    Speaker {
        clock_skew_ns: clock_skew_ms * MS,
        trim_ms: 0,
    }
}

struct Run {
    /// packet number -> its playback timestamp (host clock = true time)
    timestamps: BTreeMap<u32, u64>,
    host: Played,
    clients: Vec<Played>,
}

/// Stream `seconds` of audio from a host to the given speakers.
async fn run(speakers: &[Speaker], seconds: u64) -> Run {
    let server = Arc::new(StreamServer::new(Some(0), CODE));
    let port = server.start().await.unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));

    let host_ring = new_sample_buffer();
    let host_watch = watch(host_ring.clone(), stop.clone());
    let (packet_tx, packet_rx) = tokio::sync::mpsc::unbounded_channel();
    let _host = HostPipeline::start(server.clone(), packet_rx, Some(host_ring));

    let mut pipelines = Vec::new();
    let mut watches = Vec::new();
    for (i, speaker) in speakers.iter().enumerate() {
        let player = PlayerHandle::new();
        watches.push(watch(player.buffer(), stop.clone()));
        let conn = StreamClient::new(format!("Computer {}", i + 2))
            .connect("127.0.0.1", port, CODE)
            .await
            .expect("client joins");
        let pipeline = ClientPipeline::start(conn, player, LocalClock::skewed(speaker.clock_skew_ns));
        pipeline.set_trim_ms(speaker.trim_ms);
        pipelines.push(pipeline);
    }
    assert_eq!(server.clients().len(), speakers.len());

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
    for (speaker, pipeline) in speakers.iter().zip(&pipelines) {
        let snapshot = pipeline.snapshot();
        assert!(snapshot.connected);
        assert!(snapshot.ready, "client never synchronized: {snapshot:?}");
        assert!(
            (snapshot.offset_ms + speaker.clock_skew_ns as f64 / 1e6).abs() < 5.0,
            "measured offset {} ms for a clock skew of {} ms",
            snapshot.offset_ms,
            speaker.clock_skew_ns / MS
        );
    }

    stop.store(true, Ordering::Relaxed);
    Run {
        timestamps,
        host: host_watch.join().unwrap(),
        clients: watches.into_iter().map(|w| w.join().unwrap()).collect(),
    }
}

/// How far off, in ms, each packet was from where `expected` says it should be
struct Errors(Vec<f64>);

impl Errors {
    fn of(played: &Played, expected: impl Fn(u32) -> Option<i64>) -> Self {
        let mut errors: Vec<f64> = played
            .iter()
            .filter_map(|(n, at)| Some((*at as i64 - expected(*n)?).abs() as f64 / 1e6))
            .collect();
        errors.sort_by(|a, b| a.partial_cmp(b).unwrap());
        Self(errors)
    }

    /// The error that `percent` of packets stayed within
    fn percentile(&self, percent: usize) -> f64 {
        match self.0.len() {
            0 => f64::INFINITY,
            len => self.0[(len * percent / 100).min(len - 1)],
        }
    }

    /// Typical and near-worst error must both be small. The very worst
    /// packet is not judged: on a busy machine any one of them can be held
    /// up by the operating system for a moment. A wrong clock mapping, by
    /// contrast, shifts every packet, so it shows up in the typical error.
    fn assert_small(&self, what: &str) -> String {
        let (typical, most) = (self.percentile(50), self.percentile(90));
        // Shared build machines are slower and noisier than a real computer.
        let (typical_limit, most_limit) = if std::env::var_os("CI").is_some() {
            (15.0, 40.0)
        } else {
            (8.0, 20.0)
        };
        assert!(typical < typical_limit, "{what}: typically {typical:.1} ms off");
        assert!(most < most_limit, "{what}: 1 in 10 packets more than {most:.1} ms off");
        format!("{what} ±{typical:.1} ms")
    }
}

/// Packets that may go unplayed beyond the expected few. A device drops
/// any packet that comes due more than 60 ms late rather than play it out
/// of step, and a shared build machine can pause a whole test for a few
/// hundred milliseconds. Timing is still judged on every packet played.
fn ci_slack(total: usize) -> usize {
    if std::env::var_os("CI").is_some() {
        total / 5
    } else {
        0
    }
}

/// The packet numbers in 1..=total that were never played, as ranges
fn missing(played: &Played, total: usize) -> String {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for n in (1..=total as u32).filter(|n| !played.contains_key(n)) {
        match ranges.last_mut() {
            Some((_, end)) if *end + 1 == n => *end = n,
            _ => ranges.push((n, n)),
        }
    }
    let ranges: Vec<String> = ranges
        .iter()
        .map(|(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") })
        .collect();
    format!("missing {}", ranges.join(", "))
}

/// Every device must have played on schedule, and so together.
fn assert_in_sync(run: &Run, speakers: &[Speaker], label: &str) {
    let total = run.timestamps.len();
    let on_time = |n: u32| Some(run.timestamps[&n] as i64);
    let mut report = Vec::new();

    assert!(
        run.host.len() + 10 + ci_slack(total) >= total,
        "{label}: host played {} of {total} packets ({})",
        run.host.len(),
        missing(&run.host, total)
    );
    report.push(Errors::of(&run.host, on_time).assert_small(&format!("{label}: host")));

    for (i, (played, speaker)) in run.clients.iter().zip(speakers).enumerate() {
        let name = format!("{label}: computer {}", i + 2);
        // A client spends its first half second measuring the clock offset;
        // packets that came due before that are skipped, not played late.
        assert!(
            played.len() + 70 + ci_slack(total) >= total,
            "{name} played only {} of {total} packets ({})",
            played.len(),
            missing(played, total)
        );

        let shift = speaker.trim_ms * MS;
        let scheduled = |n: u32| Some(run.timestamps[&n] as i64 + shift);
        report.push(Errors::of(played, scheduled).assert_small(&name));

        // The point of it all: the same packet, heard at the same moment.
        let with_host = |n: u32| run.host.get(&n).map(|at| *at as i64 + shift);
        Errors::of(played, with_host).assert_small(&format!("{name} against the host"));

        for (j, other) in run.clients.iter().enumerate().skip(i + 1) {
            let other_shift = speakers[j].trim_ms * MS;
            let with_other = |n: u32| other.get(&n).map(|at| *at as i64 - other_shift + shift);
            Errors::of(played, with_other).assert_small(&format!("{name} against computer {}", j + 2));
        }
    }
    println!("{}", report.join(", "));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clocks_that_agree_play_together() {
    let speakers = [speaker(0)];
    assert_in_sync(&run(&speakers, 3).await, &speakers, "same clock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_clock_ahead_of_host_still_plays_together() {
    let speakers = [speaker(3_700)];
    assert_in_sync(&run(&speakers, 3).await, &speakers, "clock 3.7 s ahead");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_clock_behind_host_still_plays_together() {
    let speakers = [speaker(-1_300)];
    assert_in_sync(&run(&speakers, 3).await, &speakers, "clock 1.3 s behind");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn small_clock_difference_is_not_doubled() {
    // The original bug applied the offset with the wrong sign, which turned
    // a 40 ms clock difference into an 80 ms echo.
    let speakers = [speaker(40)];
    assert_in_sync(&run(&speakers, 3).await, &speakers, "clock 40 ms ahead");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn manual_trim_shifts_the_client_by_exactly_that_much() {
    let speakers = [Speaker { clock_skew_ns: 900 * MS, trim_ms: 80 }];
    assert_in_sync(&run(&speakers, 3).await, &speakers, "trim +80 ms");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn five_computers_with_different_clocks_all_play_together() {
    // A host and four speakers whose clocks are all set differently.
    let speakers = [speaker(2_500), speaker(-800), speaker(35), speaker(-12_000)];
    let run = run(&speakers, 4).await;
    assert_eq!(run.clients.len(), 4);
    assert_in_sync(&run, &speakers, "five computers");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_speaker_leaving_does_not_disturb_the_others() {
    let server = Arc::new(StreamServer::new(Some(0), CODE));
    let port = server.start().await.unwrap().port();
    let (packet_tx, packet_rx) = tokio::sync::mpsc::unbounded_channel();
    let _host = HostPipeline::start(server.clone(), packet_rx, None);

    let join = |name: &'static str| async move {
        let conn = StreamClient::new(name.into())
            .connect("127.0.0.1", port, CODE)
            .await
            .unwrap();
        ClientPipeline::start(conn, PlayerHandle::new(), LocalClock::system())
    };
    let stays = join("Stays").await;
    let leaves = join("Leaves").await;
    let late = |server: &Arc<StreamServer>| {
        let mut names: Vec<String> = server.clients().into_iter().map(|c| c.device_name).collect();
        names.sort();
        names
    };
    assert_eq!(late(&server), ["Leaves", "Stays"]);

    let feeder = tokio::spawn(async move {
        let start = proto::now_ns() + proto::PLAYOUT_DELAY_MS * 1_000_000;
        let mut tick = tokio::time::interval(Duration::from_millis(20));
        for sequence in 0u32.. {
            tick.tick().await;
            let sent = packet_tx.send(AudioPacket {
                stream_id: 1,
                sequence,
                timestamp: start + sequence as u64 * proto::CHUNK_DURATION_NS,
                samples: vec![0.0; proto::SAMPLES_PER_CHUNK],
            });
            if sent.is_err() {
                break;
            }
        }
    });

    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(stays.snapshot().ready);

    // One speaker leaves; a new one joins in the middle of the stream.
    drop(leaves);
    let joins_late = join("Joins late").await;
    tokio::time::sleep(Duration::from_millis(1500)).await;

    assert_eq!(late(&server), ["Joins late", "Stays"]);
    let stayed = stays.snapshot();
    assert!(stayed.connected && stayed.ready, "{stayed:?}");
    let joined = joins_late.snapshot();
    assert!(joined.connected && joined.ready, "{joined:?}");

    feeder.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_reports_when_the_host_goes_away() {
    let server = Arc::new(StreamServer::new(Some(0), CODE));
    let port = server.start().await.unwrap().port();
    let conn = StreamClient::new("Other Computer".into())
        .connect("127.0.0.1", port, CODE)
        .await
        .unwrap();
    let client = ClientPipeline::start(conn, PlayerHandle::new(), LocalClock::system());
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
