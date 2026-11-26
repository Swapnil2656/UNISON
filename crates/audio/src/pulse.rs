//! Sharing everything a Linux computer plays, through its sound server
//!
//! PulseAudio and PipeWire (through pipewire-pulse) both take orders from
//! `pactl`. To share the computer's sound the way macOS does:
//!
//! 1. create a private virtual output (a "null sink") called SyncSpeaker;
//! 2. move every other app's sound into it, and keep moving apps that start
//!    playing later, so the real speakers fall silent;
//! 3. record the virtual output's monitor;
//! 4. SyncSpeaker's own playback stays on the real speakers.
//!
//! Stopping moves every app back and removes the virtual output. If the app
//! is killed before it can do that, the next start cleans up first.
//!
//! `pactl` is run with `LC_ALL=C` so its output can be read on any system
//! language. The parsing is plain code and is tested on every platform.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

/// Name of the virtual output that collects every app's sound
pub const SHARE_SINK: &str = "syncspeaker_share";

/// One playback stream as `pactl list sink-inputs` describes it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinkInput {
    pub index: u32,
    /// Index of the output it plays to
    pub sink: u32,
    pub process_id: Option<u32>,
}

/// One recording stream as `pactl list source-outputs` describes it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceOutput {
    pub index: u32,
    pub process_id: Option<u32>,
}

/// Read the blocks of `pactl list sink-inputs` / `source-outputs`
/// (header `Sink Input #12` or `Source Output #7`) into
/// (index, owning sink or source, process id).
fn parse_blocks(text: &str, header: &str, owner_key: &str) -> Vec<(u32, Option<u32>, Option<u32>)> {
    let mut items = Vec::new();
    let mut current: Option<(u32, Option<u32>, Option<u32>)> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(header) {
            if let Some(done) = current.take() {
                items.push(done);
            }
            current = rest.trim().parse().ok().map(|index| (index, None, None));
            continue;
        }
        let Some(item) = current.as_mut() else { continue };
        if let Some(value) = trimmed.strip_prefix(owner_key) {
            item.1 = value.trim().parse().ok();
        } else if let Some(value) = trimmed.strip_prefix("application.process.id = ") {
            item.2 = value.trim().trim_matches('"').parse().ok();
        }
    }
    items.extend(current);
    items
}

pub fn parse_sink_inputs(text: &str) -> Vec<SinkInput> {
    parse_blocks(text, "Sink Input #", "Sink:")
        .into_iter()
        .filter_map(|(index, sink, process_id)| Some(SinkInput { index, sink: sink?, process_id }))
        .collect()
}

pub fn parse_source_outputs(text: &str) -> Vec<SourceOutput> {
    parse_blocks(text, "Source Output #", "Source:")
        .into_iter()
        .map(|(index, _, process_id)| SourceOutput { index, process_id })
        .collect()
}

/// The default output named in `pactl info`
pub fn parse_default_sink(info: &str) -> Option<String> {
    info.lines()
        .find_map(|line| line.trim().strip_prefix("Default Sink:"))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// Index of the output called `name` in `pactl list short sinks`
pub fn parse_sink_index(short_sinks: &str, name: &str) -> Option<u32> {
    short_sinks.lines().find_map(|line| {
        let mut fields = line.split('\t');
        let index = fields.next()?.trim().parse().ok()?;
        (fields.next()?.trim() == name).then_some(index)
    })
}

/// Modules in `pactl list short modules` that created `sink_name`
pub fn parse_share_modules(short_modules: &str, sink_name: &str) -> Vec<u32> {
    let marker = format!("sink_name={sink_name}");
    short_modules
        .lines()
        .filter(|line| line.contains("module-null-sink") && line.split_whitespace().any(|w| w == marker))
        .filter_map(|line| line.split('\t').next()?.trim().parse().ok())
        .collect()
}

/// The stream index in a `pactl subscribe` line about a new playback stream
pub fn parse_new_sink_input_event(line: &str) -> Option<u32> {
    line.trim()
        .strip_prefix("Event 'new' on sink-input #")
        .and_then(|rest| rest.trim().parse().ok())
}

#[cfg(target_os = "linux")]
pub(crate) mod session {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use anyhow::{bail, Context, Result};
    use tracing::{info, warn};

    use super::*;

    fn pactl(args: &[&str]) -> Result<String> {
        let output = Command::new("pactl")
            .args(args)
            .env("LC_ALL", "C")
            .output()
            .context("pactl is not available (install pulseaudio-utils or pipewire-pulse)")?;
        if !output.status.success() {
            bail!(
                "pactl {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Whether a PulseAudio-compatible sound server answers
    pub fn available() -> bool {
        pactl(&["info"]).is_ok()
    }

    fn sink_inputs() -> Vec<SinkInput> {
        pactl(&["list", "sink-inputs"]).map(|t| parse_sink_inputs(&t)).unwrap_or_default()
    }

    fn move_sink_input(index: u32, sink: &str) {
        if let Err(e) = pactl(&["move-sink-input", &index.to_string(), sink]) {
            warn!("Could not move playback stream {index}: {e:#}");
        }
    }

    /// Remove virtual outputs left behind by an earlier run that was killed
    fn clean_up_leftovers() {
        if let Ok(modules) = pactl(&["list", "short", "modules"]) {
            for module in parse_share_modules(&modules, SHARE_SINK) {
                let _ = pactl(&["unload-module", &module.to_string()]);
                info!("Removed a SyncSpeaker output left from an earlier run");
            }
        }
    }

    /// The virtual output with every other app's sound moved into it
    pub struct Share {
        module: u32,
        original_sink: String,
        watcher: Option<Child>,
        stopping: Arc<AtomicBool>,
    }

    impl Share {
        pub fn start() -> Result<Self> {
            clean_up_leftovers();
            let info = pactl(&["info"]).context("No PulseAudio or PipeWire sound server is running")?;
            let original_sink = parse_default_sink(&info).context("The sound server reports no default output")?;

            let module: u32 = pactl(&[
                "load-module",
                "module-null-sink",
                &format!("sink_name={SHARE_SINK}"),
                "sink_properties=device.description=SyncSpeaker",
            ])?
            .trim()
            .parse()
            .context("Unexpected answer when creating the SyncSpeaker output")?;

            let me = std::process::id();
            for input in sink_inputs() {
                if input.process_id != Some(me) {
                    move_sink_input(input.index, SHARE_SINK);
                }
            }

            // Keep moving apps that start playing while hosting.
            let stopping = Arc::new(AtomicBool::new(false));
            let watcher = Command::new("pactl")
                .args(["subscribe"])
                .env("LC_ALL", "C")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()
                .map(|mut child| {
                    let stdout = child.stdout.take();
                    let stopping = stopping.clone();
                    std::thread::spawn(move || {
                        let Some(stdout) = stdout else { return };
                        for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                            if stopping.load(Ordering::Relaxed) {
                                return;
                            }
                            let Some(index) = parse_new_sink_input_event(&line) else { continue };
                            if let Some(input) = sink_inputs().into_iter().find(|s| s.index == index) {
                                if input.process_id != Some(me) {
                                    move_sink_input(index, SHARE_SINK);
                                }
                            }
                        }
                    });
                    child
                });

            info!("Sharing this computer's sound through {SHARE_SINK} (was playing to {original_sink})");
            Ok(Self { module, original_sink, watcher, stopping })
        }

        /// Point this process's recording at the virtual output's monitor.
        /// Waits for the recording stream to appear.
        pub fn attach_recording(&self) -> Result<()> {
            let me = std::process::id();
            let monitor = format!("{SHARE_SINK}.monitor");
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let outputs = pactl(&["list", "source-outputs"]).map(|t| parse_source_outputs(&t)).unwrap_or_default();
                let mine: Vec<_> = outputs.iter().filter(|o| o.process_id == Some(me)).collect();
                if !mine.is_empty() {
                    for output in mine {
                        pactl(&["move-source-output", &output.index.to_string(), &monitor])?;
                    }
                    return Ok(());
                }
                if Instant::now() > deadline {
                    bail!("The sound server did not show SyncSpeaker's recording stream");
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    impl Drop for Share {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Relaxed);
            if let Some(mut watcher) = self.watcher.take() {
                let _ = watcher.kill();
                let _ = watcher.wait();
            }
            // Give every app back its speakers, then remove the virtual output.
            if let Ok(sinks) = pactl(&["list", "short", "sinks"]) {
                if let Some(share) = parse_sink_index(&sinks, SHARE_SINK) {
                    for input in sink_inputs().into_iter().filter(|i| i.sink == share) {
                        move_sink_input(input.index, &self.original_sink);
                    }
                }
            }
            let _ = pactl(&["unload-module", &self.module.to_string()]);
            info!("Stopped sharing; sound goes to {} again", self.original_sink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINK_INPUTS: &str = "Sink Input #42
	Driver: protocol-native.c
	Owner Module: 10
	Client: 77
	Sink: 0
	Sample Specification: float32le 2ch 48000Hz
	Properties:
		application.name = \"Firefox\"
		application.process.id = \"3311\"
		media.name = \"Playback\"

Sink Input #43
	Driver: protocol-native.c
	Client: 78
	Sink: 3
	Properties:
		application.name = \"SyncSpeaker\"
		application.process.id = \"9001\"

Sink Input #44
	Driver: PipeWire
	Sink: 0
	Properties:
		media.name = \"no process id\"
";

    #[test]
    fn playback_streams_with_their_output_and_process() {
        assert_eq!(
            parse_sink_inputs(SINK_INPUTS),
            vec![
                SinkInput { index: 42, sink: 0, process_id: Some(3311) },
                SinkInput { index: 43, sink: 3, process_id: Some(9001) },
                SinkInput { index: 44, sink: 0, process_id: None },
            ]
        );
        assert!(parse_sink_inputs("").is_empty());
    }

    #[test]
    fn recording_streams_with_their_process() {
        let text = "Source Output #5
	Source: 1
	Properties:
		application.process.id = \"9001\"
Source Output #6
	Source: 1
";
        assert_eq!(
            parse_source_outputs(text),
            vec![
                SourceOutput { index: 5, process_id: Some(9001) },
                SourceOutput { index: 6, process_id: None },
            ]
        );
    }

    #[test]
    fn default_output_from_server_info() {
        let info = "Server String: /run/user/1000/pulse/native
Server Name: PulseAudio (on PipeWire 1.0.5)
Default Sink: alsa_output.pci-0000_00_1f.3.analog-stereo
Default Source: alsa_input.pci-0000_00_1f.3.analog-stereo
";
        assert_eq!(parse_default_sink(info).as_deref(), Some("alsa_output.pci-0000_00_1f.3.analog-stereo"));
        assert_eq!(parse_default_sink("Default Sink: \n"), None);
    }

    #[test]
    fn output_index_by_name() {
        let sinks = "0\talsa_output.pci.analog-stereo\tmodule-alsa-card.c\ts16le 2ch 44100Hz\tRUNNING
3\tsyncspeaker_share\tmodule-null-sink.c\tfloat32le 2ch 48000Hz\tIDLE
";
        assert_eq!(parse_sink_index(sinks, SHARE_SINK), Some(3));
        assert_eq!(parse_sink_index(sinks, "missing"), None);
    }

    #[test]
    fn leftover_outputs_are_recognised_and_nothing_else() {
        let modules = "24\tmodule-null-sink\tsink_name=syncspeaker_share sink_properties=device.description=SyncSpeaker
25\tmodule-null-sink\tsink_name=other_app
26\tmodule-null-sink\tsink_name=syncspeaker_share_extra
";
        assert_eq!(parse_share_modules(modules, SHARE_SINK), vec![24]);
    }

    #[test]
    fn new_playback_events() {
        assert_eq!(parse_new_sink_input_event("Event 'new' on sink-input #57"), Some(57));
        assert_eq!(parse_new_sink_input_event("Event 'change' on sink-input #57"), None);
        assert_eq!(parse_new_sink_input_event("Event 'new' on source-output #3"), None);
    }
}
