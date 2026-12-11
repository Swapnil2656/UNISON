//! Playing a WAV file as the session's sound
//!
//! Chunks are read in real time and stamped exactly like live capture: each
//! is due `playout_delay` after the moment it is "captured". Pausing,
//! seeking and stopping restart that timeline; looping continues it without
//! a gap.
//!
//! A pause, stop or seek is sent down the same channel as the chunks, as a
//! `HostInput::Flush`, so it reaches the speakers after the last chunk of
//! the old timeline and before the first of the new one.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use serde::Serialize;
use syncspeaker_audio::FileStream;
use syncspeaker_protocol::{self as proto, AudioPacket, Message, SeekMessage};
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use crate::HostInput;

const TICK: Duration = Duration::from_millis(5);

/// Where playback of the file stands
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Transport {
    pub file_name: String,
    pub playing: bool,
    pub looping: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
}

struct State {
    stream: FileStream,
    /// Where chunks and timeline jumps go. Only used with the lock held, so
    /// they go out in the order they happen.
    packets: UnboundedSender<HostInput>,
    playing: bool,
    looping: bool,
    /// When the next chunk must be heard (host clock); `None` until playing
    next_timestamp: Option<u64>,
    sequence: u32,
}

/// A WAV file being played into the session
pub struct FilePlayer {
    state: Arc<Mutex<State>>,
    playout_delay_ns: u64,
    task: JoinHandle<()>,
}

impl FilePlayer {
    /// Open `path` and play it (if `play`) into `packets`
    pub fn start(path: &Path, packets: UnboundedSender<HostInput>, playout_delay_ns: u64, play: bool) -> Result<Self> {
        let state = Arc::new(Mutex::new(State {
            stream: FileStream::open(path)?,
            packets,
            playing: play,
            looping: false,
            next_timestamp: None,
            sequence: 1,
        }));

        let task = {
            let state = state.clone();
            tokio::spawn(async move {
                loop {
                    if !produce_due(&state, playout_delay_ns) {
                        return; // nobody is listening any more
                    }
                    tokio::time::sleep(TICK).await;
                }
            })
        };
        Ok(Self { state, playout_delay_ns, task })
    }

    pub fn play(&self) {
        let mut state = self.state.lock().unwrap();
        if state.stream.at_end() {
            let _ = state.stream.seek(0);
        }
        state.playing = true;
    }

    /// Stop sending; the position is kept. Returns whether it was playing.
    /// If it was, the speakers are told to drop what they have queued.
    pub fn pause(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        let was = state.playing;
        state.playing = false;
        state.next_timestamp = None;
        if was {
            state.flush(Message::Pause);
        }
        was
    }

    /// Pause and go back to the start; the speakers drop what they have queued
    pub fn stop(&self) {
        let mut state = self.state.lock().unwrap();
        state.playing = false;
        state.next_timestamp = None;
        let _ = state.stream.seek(0);
        state.flush(Message::Stop);
    }

    /// Carry on from `position_ms`; the speakers drop what they have queued
    pub fn seek(&self, position_ms: u64) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        state.stream.seek(position_ms)?;
        // Start a new timeline.
        state.next_timestamp = None;
        state.flush(Message::Seek(SeekMessage { position: position_ms * 1_000_000 }));
        Ok(())
    }

    pub fn set_loop(&self, looping: bool) {
        self.state.lock().unwrap().looping = looping;
    }

    pub fn transport(&self) -> Transport {
        let state = self.state.lock().unwrap();
        Transport {
            file_name: state
                .stream
                .path()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            playing: state.playing,
            looping: state.looping,
            position_ms: state.stream.position_ms(),
            duration_ms: state.stream.duration_ms(),
        }
    }

    pub fn playout_delay_ms(&self) -> u64 {
        self.playout_delay_ns / 1_000_000
    }
}

impl Drop for FilePlayer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl State {
    /// Mark a jump in the timeline after everything already sent
    fn flush(&self, message: Message) {
        // An error only means nobody is listening any more.
        let _ = self.packets.send(HostInput::Flush(message));
    }
}

/// Send every chunk whose moment has come. False once the channel is closed.
fn produce_due(state: &Mutex<State>, delay_ns: u64) -> bool {
    let mut state = state.lock().unwrap();
    if !state.playing {
        return !state.packets.is_closed();
    }
    let now = proto::now_ns();
    let mut next = state.next_timestamp.unwrap_or(now + delay_ns);

    // A chunk is "captured" `delay` before it is due, as with live capture.
    while next.saturating_sub(delay_ns) <= now {
        let chunk = match state.stream.next_chunk() {
            Some(chunk) => chunk,
            None if state.looping && state.stream.seek(0).is_ok() => match state.stream.next_chunk() {
                Some(chunk) => chunk,
                None => break, // an empty file
            },
            None => {
                // The end: stop, ready to play again from the start.
                state.playing = false;
                state.next_timestamp = None;
                return !state.packets.is_closed();
            }
        };
        let packet = AudioPacket {
            stream_id: 1,
            sequence: state.sequence,
            timestamp: next,
            samples: chunk,
        };
        state.sequence = state.sequence.wrapping_add(1);
        if state.packets.send(HostInput::Audio(packet)).is_err() {
            return false;
        }
        next += proto::CHUNK_DURATION_NS;
    }
    state.next_timestamp = Some(next);
    true
}
