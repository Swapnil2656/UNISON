//! The host's per-speaker controls, end to end over local connections:
//! settings reach the right speaker and change what it plays.

use std::sync::Arc;
use std::time::{Duration, Instant};

use syncspeaker_audio::PlayerHandle;
use syncspeaker_engine::{ClientPipeline, ClientSnapshot, HostInput, HostPipeline, LocalClock, SpeakerMixer};
use syncspeaker_network::{StreamClient, StreamServer};
use syncspeaker_protocol::{self as proto, AudioPacket, ChannelMode, Message, TestTone};
use tokio::sync::mpsc::UnboundedSender;

const CODE: &str = "48213";

struct Session {
    server: Arc<StreamServer>,
    port: u16,
    mixer: Arc<SpeakerMixer>,
    _host: HostPipeline,
    /// The host's input, shared with the feeder
    input: UnboundedSender<HostInput>,
    feeder: tokio::task::JoinHandle<()>,
}

impl Session {
    /// Stop the feeder. Once this returns its last packet is in the host's
    /// input, so whatever is sent next goes out after it.
    async fn stop_feeding(&mut self) {
        self.feeder.abort();
        let _ = (&mut self.feeder).await;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.feeder.abort();
    }
}

/// A host streaming a constant (left 0.4, right 0.8) signal in real time
async fn session() -> Session {
    let server = Arc::new(StreamServer::new(Some(0), CODE));
    let port = server.start().await.unwrap().port();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let host = HostPipeline::start(server.clone(), rx, None);
    let mixer = SpeakerMixer::start(server.clone());
    let feeder = tokio::spawn(feed(tx.clone()));
    Session { server, port, mixer, _host: host, input: tx, feeder }
}

fn packet(sequence: u32, timestamp: u64, frame: (f32, f32)) -> HostInput {
    let samples = (0..proto::SAMPLES_PER_CHUNK).map(|i| if i % 2 == 0 { frame.0 } else { frame.1 }).collect();
    HostInput::Audio(AudioPacket { stream_id: 1, sequence, timestamp, samples })
}

async fn feed(tx: UnboundedSender<HostInput>) {
    // Short playout delay keeps the tests quick.
    let start = proto::now_ns() + 150_000_000;
    let mut tick = tokio::time::interval(Duration::from_millis(20));
    for sequence in 0u32.. {
        tick.tick().await;
        let timestamp = start + sequence as u64 * proto::CHUNK_DURATION_NS;
        if tx.send(packet(sequence, timestamp, (0.4, 0.8))).is_err() {
            return;
        }
    }
}

async fn join(port: u16, name: &str) -> (ClientPipeline, PlayerHandle) {
    let conn = StreamClient::new(name.into()).connect("127.0.0.1", port, CODE).await.unwrap();
    let player = PlayerHandle::new();
    (ClientPipeline::start(conn, player.clone(), LocalClock::system()), player)
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The most recent stereo frame the speaker queued for its sound card
fn last_frame(player: &PlayerHandle) -> Option<(f32, f32)> {
    let ring = player.buffer();
    let ring = ring.lock().unwrap();
    let n = ring.len();
    (n >= 2).then(|| (ring[n - 2], ring[n - 1]))
}

fn id_of(server: &StreamServer, name: &str) -> uuid::Uuid {
    server.clients().into_iter().find(|c| c.device_name == name).unwrap().device_id
}

/// Nothing queued on the speaker, neither waiting for its time nor for the
/// sound card
fn silent(speaker: &ClientPipeline, player: &PlayerHandle) -> bool {
    speaker.snapshot().buffer_ms == 0.0 && player.buffer().lock().unwrap().is_empty()
}

/// Silent now, and still silent `how_long` later
async fn stays_silent(speaker: &ClientPipeline, player: &PlayerHandle, how_long: Duration) {
    until("buffers emptied", || silent(speaker, player)).await;
    let end = Instant::now() + how_long;
    while Instant::now() < end {
        assert!(silent(speaker, player), "audio from before the pause reached the speaker after it");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn plays(player: &PlayerHandle, frame: (f32, f32)) {
    until(&format!("speaker plays {frame:?}"), || {
        last_frame(player).is_some_and(|(l, r)| (l - frame.0).abs() < 1e-4 && (r - frame.1).abs() < 1e-4)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn settings_reach_one_speaker_and_change_what_it_plays() {
    let s = session().await;
    let (_a, player_a) = join(s.port, "Kitchen").await;
    let (_b, player_b) = join(s.port, "Desk").await;
    plays(&player_a, (0.4, 0.8)).await;
    plays(&player_b, (0.4, 0.8)).await;

    s.mixer.update("Kitchen", |setup| {
        setup.settings.channel_mode = ChannelMode::Right;
        setup.settings.volume = 0.5;
    });
    plays(&player_a, (0.4, 0.4)).await; // right channel at half volume
    plays(&player_b, (0.4, 0.8)).await; // the other speaker is untouched

    s.mixer.update("Desk", |setup| {
        setup.settings.phase_inverted = true;
        setup.settings.balance = 1.0;
    });
    plays(&player_b, (0.0, -0.8)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn solo_silences_every_other_speaker_until_released() {
    let s = session().await;
    let (_a, player_a) = join(s.port, "Kitchen").await;
    let (_b, player_b) = join(s.port, "Desk").await;
    plays(&player_a, (0.4, 0.8)).await;

    s.mixer.update("Desk", |setup| setup.solo = true);
    plays(&player_a, (0.0, 0.0)).await;
    plays(&player_b, (0.4, 0.8)).await;

    s.mixer.update("Desk", |setup| setup.solo = false);
    plays(&player_a, (0.4, 0.8)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_speaker_that_rejoins_keeps_its_settings() {
    let s = session().await;
    s.mixer.update("Kitchen", |setup| setup.settings.channel_mode = ChannelMode::Left);
    let (first, player) = join(s.port, "Kitchen").await;
    plays(&player, (0.4, 0.4)).await;
    drop(first);
    until("speaker gone", || s.server.clients().is_empty()).await;

    let (_again, player) = join(s.port, "Kitchen").await;
    plays(&player, (0.4, 0.4)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_tone_reaches_only_the_chosen_speaker() {
    let s = session().await;
    let (_a, player_a) = join(s.port, "Kitchen").await;
    let (_b, player_b) = join(s.port, "Desk").await;
    until("both joined", || s.server.clients().len() == 2).await;

    let tone = Message::TestTone(TestTone { frequency_hz: 440.0, duration_ms: 1500 });
    assert!(s.server.send_to(id_of(&s.server, "Kitchen"), &tone));
    until("tone playing", || player_a.tone_playing()).await;
    assert!(!player_b.tone_playing());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removing_a_speaker_tells_it_why() {
    let s = session().await;
    let (speaker, _player) = join(s.port, "Kitchen").await;
    until("joined", || s.server.clients().len() == 1).await;

    assert!(s.server.remove_client(id_of(&s.server, "Kitchen"), "Removed by the host."));
    until("disconnected", || !speaker.is_connected()).await;
    let snapshot: ClientSnapshot = speaker.snapshot();
    assert_eq!(snapshot.ended_reason.as_deref(), Some("Removed by the host."));
    until("host forgets it", || s.server.clients().is_empty()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_silences_speakers_at_once() {
    let mut s = session().await;
    let (speaker, player) = join(s.port, "Kitchen").await;
    plays(&player, (0.4, 0.8)).await;

    s.stop_feeding().await; // the host stops sending...
    s.input.send(HostInput::Flush(Message::Pause)).unwrap(); // ...and says so, right behind the last packet
    stays_silent(&speaker, &player, Duration::from_millis(300)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn audio_sent_just_before_a_pause_is_never_played() {
    let mut s = session().await;
    let (speaker, player) = join(s.port, "Kitchen").await;
    plays(&player, (0.4, 0.8)).await;
    s.stop_feeding().await;

    // A burst of audio with the pause right behind it, as a file player
    // sends them when paused mid-burst. The pause must not overtake any of
    // it: whatever arrived after the pause would be played.
    let start = proto::now_ns() + 200_000_000;
    for n in 0..25u32 {
        let timestamp = start + n as u64 * proto::CHUNK_DURATION_NS;
        s.input.send(packet(1_000_000 + n, timestamp, (0.6, 0.6))).unwrap();
    }
    s.input.send(HostInput::Flush(Message::Pause)).unwrap();

    // Long enough for the whole burst to have come due.
    stays_silent(&speaker, &player, Duration::from_millis(900)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn speakers_report_to_the_host() {
    let s = session().await;
    let (_speaker, _player) = join(s.port, "Kitchen").await;
    until("report received", || {
        s.server
            .clients()
            .first()
            .and_then(|c| c.report)
            .is_some_and(|r| r.synced && r.packets_received > 0)
    })
    .await;
    // No sound card in this test, so the latency is reported as unknown.
    let report = s.server.clients()[0].report.unwrap();
    assert!(report.output_latency_ms < 0.0);
    assert!(report.rtt_ms >= 0.0);
}
