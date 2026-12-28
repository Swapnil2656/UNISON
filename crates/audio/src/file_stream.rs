//! Reading an audio file as a stream of 20 ms packets
//!
//! Supports WAV natively (via `hound`) and MP3, FLAC, OGG/Vorbis, AAC, and
//! M4A (via `symphonia`). Files are read a piece at a time and converted on
//! the fly to the stream format, 48 kHz stereo f32, whatever the file's own
//! rate, channels and sample type. Seeking jumps straight to the position.

use std::collections::VecDeque;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use hound::{SampleFormat, WavReader};
use serde::Serialize;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;
use syncspeaker_protocol::{DEFAULT_SAMPLE_RATE, FRAMES_PER_CHUNK, SAMPLES_PER_CHUNK};

/// File extensions supported by `FileStream` and `audio_file_info`
pub const SUPPORTED_AUDIO_EXTENSIONS: &[&str] = &["wav", "mp3", "flac", "ogg", "m4a", "aac"];

/// What an audio file holds, read from its header without decoding it all
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudioFileInfo {
    /// File name without the folder
    pub name: String,
    pub file_path: String,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
    pub file_size_bytes: u64,
}

/// Read an audio file's metadata. Fails with a clear message for corrupt or
/// unsupported files.
pub fn audio_file_info(path: &Path) -> Result<AudioFileInfo> {
    let file_size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_path = path.to_string_lossy().into_owned();

    if let Ok(reader) = open_wav(path) {
        let spec = reader.spec();
        let frames = reader.duration() as u64;
        return Ok(AudioFileInfo {
            name,
            file_path,
            duration_ms: frames * 1000 / spec.sample_rate.max(1) as u64,
            sample_rate: spec.sample_rate,
            channels: spec.channels,
            bit_depth: spec.bits_per_sample,
            file_size_bytes,
        });
    }

    let reader = open_symphonia(path)?;
    Ok(AudioFileInfo {
        name,
        file_path,
        duration_ms: reader.total_frames * 1000 / reader.sample_rate.max(1) as u64,
        sample_rate: reader.sample_rate,
        channels: reader.channels as u16,
        bit_depth: reader.bits,
        file_size_bytes,
    })
}

fn open_wav(path: &Path) -> Result<WavReader<BufReader<File>>> {
    let reader = WavReader::open(path).with_context(|| {
        format!(
            "'{}' could not be read as a WAV file.",
            path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
        )
    })?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        bail!("The WAV file has no audio channels");
    }
    match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Float, 32) | (SampleFormat::Int, 8 | 16 | 24 | 32) => Ok(reader),
        (format, bits) => bail!("{bits}-bit {format:?} WAV files are not supported"),
    }
}

struct SymphoniaReader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    sample_rate: u32,
    channels: usize,
    bits: u16,
    total_frames: u64,
    buffered: VecDeque<[f32; 2]>,
    sample_buf: Option<SampleBuffer<f32>>,
}

fn open_symphonia(path: &Path) -> Result<SymphoniaReader> {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file = File::open(path)
        .with_context(|| format!("Could not open '{file_name}'"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .with_context(|| {
            format!(
                "'{file_name}' is not a supported audio file. Supported formats: WAV, MP3, FLAC, OGG, M4A, AAC."
            )
        })?;

    let format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .with_context(|| format!("'{file_name}' contains no playable audio track"))?;

    let track_id = track.id;
    let params = &track.codec_params;
    let sample_rate = params
        .sample_rate
        .with_context(|| format!("'{file_name}' has no sample rate"))?;
    let channels = params
        .channels
        .map(|c| c.count())
        .unwrap_or(2)
        .max(1);
    let bits = params.bits_per_sample.unwrap_or(16) as u16;
    let total_frames = params.n_frames.unwrap_or(0);

    let decoder = symphonia::default::get_codecs()
        .make(params, &DecoderOptions::default())
        .with_context(|| format!("Could not decode '{file_name}'"))?;

    Ok(SymphoniaReader {
        format,
        decoder,
        track_id,
        sample_rate,
        channels,
        bits,
        total_frames,
        buffered: VecDeque::with_capacity(4096),
        sample_buf: None,
    })
}

impl SymphoniaReader {
    fn next_frame(&mut self) -> Option<[f32; 2]> {
        while self.buffered.is_empty() {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return None;
                }
                Err(_) => return None,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => return None,
            };
            let ch = decoded.spec().channels.count().max(1);
            let spec = *decoded.spec();
            let duration = decoded.capacity() as u64;
            let buf = self
                .sample_buf
                .get_or_insert_with(|| SampleBuffer::<f32>::new(duration, spec));
            if buf.capacity() < decoded.frames() * ch {
                *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            }
            buf.copy_interleaved_ref(decoded);
            let samples = buf.samples();
            for frame in samples.chunks_exact(ch) {
                let left = frame[0];
                let right = if ch >= 2 { frame[1] } else { left };
                self.buffered.push_back([left, right]);
            }
        }
        self.buffered.pop_front()
    }

    fn seek(&mut self, position_ms: u64) -> Result<()> {
        let secs = position_ms / 1000;
        let frac = (position_ms % 1000) as f64 / 1000.0;
        let _ = self.format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: Time::new(secs, frac),
                track_id: Some(self.track_id),
            },
        )?;
        self.decoder.reset();
        self.buffered.clear();
        Ok(())
    }
}

enum SourceBackend {
    Wav {
        reader: WavReader<BufReader<File>>,
        format: SampleFormat,
    },
    Symphonia(Box<SymphoniaReader>),
}

/// An audio file, read as consecutive 20 ms chunks of 48 kHz stereo audio
pub struct FileStream {
    path: PathBuf,
    backend: SourceBackend,
    channels: usize,
    sample_rate: u32,
    bits: u16,
    /// Frames in the file (may be 0 for streams without known duration)
    total_frames: u64,
    /// Next frame of the file to read
    file_pos: u64,
    /// File frames consumed per output frame
    step: f64,
    /// Position of the next output frame between `prev` and `cur`
    frac: f64,
    prev: [f32; 2],
    cur: [f32; 2],
    /// Converted samples not yet handed out
    pending: Vec<f32>,
    at_end: bool,
}

impl FileStream {
    pub fn open(path: &Path) -> Result<Self> {
        let (backend, sample_rate, channels, bits, total_frames) = if let Ok(reader) = open_wav(path) {
            let spec = reader.spec();
            let frames = reader.duration() as u64;
            (
                SourceBackend::Wav {
                    reader,
                    format: spec.sample_format,
                },
                spec.sample_rate,
                spec.channels as usize,
                spec.bits_per_sample,
                frames,
            )
        } else {
            let reader = open_symphonia(path)?;
            let sr = reader.sample_rate;
            let ch = reader.channels;
            let bits = reader.bits;
            let frames = reader.total_frames;
            (SourceBackend::Symphonia(Box::new(reader)), sr, ch, bits, frames)
        };

        let mut stream = Self {
            path: path.to_path_buf(),
            backend,
            channels,
            sample_rate,
            bits,
            total_frames,
            file_pos: 0,
            step: sample_rate as f64 / DEFAULT_SAMPLE_RATE as f64,
            frac: 0.0,
            prev: [0.0; 2],
            cur: [0.0; 2],
            pending: Vec::with_capacity(SAMPLES_PER_CHUNK * 2),
            at_end: false,
        };
        stream.prime();
        Ok(stream)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn duration_ms(&self) -> u64 {
        self.total_frames * 1000 / self.sample_rate.max(1) as u64
    }

    /// Where the next chunk starts, in milliseconds from the beginning
    pub fn position_ms(&self) -> u64 {
        // Converted audio still waiting has not been handed out yet.
        let pending_ms = (self.pending.len() / 2) as u64 * 1000 / DEFAULT_SAMPLE_RATE as u64;
        let read_ms = self.file_pos.saturating_sub(1) * 1000 / self.sample_rate.max(1) as u64;
        let pos = read_ms.saturating_sub(pending_ms);
        if self.total_frames > 0 {
            pos.min(self.duration_ms())
        } else {
            pos
        }
    }

    pub fn at_end(&self) -> bool {
        self.at_end && self.pending.is_empty()
    }

    /// Continue from `position_ms`
    pub fn seek(&mut self, position_ms: u64) -> Result<()> {
        let clamped_ms = if self.total_frames > 0 {
            position_ms.min(self.duration_ms())
        } else {
            position_ms
        };
        let frame = clamped_ms * self.sample_rate as u64 / 1000;
        let frame = if self.total_frames > 0 {
            frame.min(self.total_frames)
        } else {
            frame
        };
        match &mut self.backend {
            SourceBackend::Wav { reader, .. } => {
                reader
                    .seek(frame as u32)
                    .context("Could not seek in the WAV file")?;
            }
            SourceBackend::Symphonia(reader) => {
                reader.seek(clamped_ms).context("Could not seek in the audio file")?;
            }
        }
        self.file_pos = frame;
        self.frac = 0.0;
        self.pending.clear();
        self.at_end = false;
        self.prime();
        Ok(())
    }

    /// The next 20 ms (960 frames of 48 kHz stereo), or `None` at the end of
    /// the file. The last chunk is padded with silence.
    pub fn next_chunk(&mut self) -> Option<Vec<f32>> {
        while self.pending.len() < SAMPLES_PER_CHUNK && !self.at_end {
            self.convert_some(FRAMES_PER_CHUNK);
        }
        if self.pending.is_empty() {
            return None;
        }
        let take = self.pending.len().min(SAMPLES_PER_CHUNK);
        let mut chunk: Vec<f32> = self.pending.drain(..take).collect();
        chunk.resize(SAMPLES_PER_CHUNK, 0.0);
        Some(chunk)
    }

    /// Load the first two frames the interpolation works between
    fn prime(&mut self) {
        let Some(first) = self.read_frame() else {
            self.prev = [0.0; 2];
            self.cur = [0.0; 2];
            self.at_end = true;
            return;
        };
        self.prev = first;
        match self.read_frame() {
            Some(frame) => self.cur = frame,
            None => {
                self.cur = self.prev;
                // A one-frame file (or the very last frame): emit it once.
                self.pending.extend_from_slice(&self.prev);
                self.at_end = true;
            }
        }
    }

    /// Produce up to `frames` output frames
    fn convert_some(&mut self, frames: usize) {
        for _ in 0..frames {
            let t = self.frac as f32;
            self.pending.push(self.prev[0] + (self.cur[0] - self.prev[0]) * t);
            self.pending.push(self.prev[1] + (self.cur[1] - self.prev[1]) * t);

            self.frac += self.step;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                self.prev = self.cur;
                match self.read_frame() {
                    Some(frame) => self.cur = frame,
                    None => {
                        self.at_end = true;
                        return;
                    }
                }
            }
        }
    }

    /// One frame of the file as (left, right): mono is copied to both,
    /// channels beyond the first two are left out
    fn read_frame(&mut self) -> Option<[f32; 2]> {
        match &mut self.backend {
            SourceBackend::Wav { reader, format } => {
                if self.file_pos >= self.total_frames {
                    return None;
                }
                let mut frame = [0.0f32; 2];
                for c in 0..self.channels {
                    let sample = match (*format, self.bits) {
                        (SampleFormat::Float, _) => reader.samples::<f32>().next()?.ok(),
                        (SampleFormat::Int, 8) => reader.samples::<i8>().next()?.ok().map(|s| s as f32 / 128.0),
                        (SampleFormat::Int, 16) => reader.samples::<i16>().next()?.ok().map(|s| s as f32 / 32_768.0),
                        (SampleFormat::Int, 24) => reader.samples::<i32>().next()?.ok().map(|s| s as f32 / 8_388_608.0),
                        (SampleFormat::Int, _) => reader.samples::<i32>().next()?.ok().map(|s| s as f32 / 2_147_483_648.0),
                    }?;
                    if let Some(slot) = frame.get_mut(c) {
                        *slot = sample;
                    }
                }
                if self.channels == 1 {
                    frame[1] = frame[0];
                }
                self.file_pos += 1;
                Some(frame)
            }
            SourceBackend::Symphonia(reader) => {
                let frame = reader.next_frame()?;
                self.file_pos += 1;
                Some(frame)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{WavSpec, WavWriter};

    fn temp_wav(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("syncspeaker-test-{}-{name}.wav", std::process::id()))
    }

    /// Write a WAV whose frame `n` holds (n / frames, -n / frames) scaled to the format
    fn write_ramp(path: &Path, rate: u32, channels: u16, bits: u16, float: bool, frames: u32) {
        let spec = WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: bits,
            sample_format: if float { SampleFormat::Float } else { SampleFormat::Int },
        };
        let mut w = WavWriter::create(path, spec).unwrap();
        for n in 0..frames {
            let v = 0.5 * n as f32 / frames as f32;
            for c in 0..channels {
                let s = if c % 2 == 0 { v } else { -v };
                match (float, bits) {
                    (true, _) => w.write_sample(s).unwrap(),
                    (false, 8) => w.write_sample((s * 127.0) as i8).unwrap(),
                    (false, 16) => w.write_sample((s * 32_767.0) as i16).unwrap(),
                    (false, 24) => w.write_sample((s * 8_388_607.0) as i32).unwrap(),
                    (false, _) => w.write_sample((s * 2_147_483_647.0) as i32).unwrap(),
                }
            }
        }
        w.finalize().unwrap();
    }

    fn all_chunks(stream: &mut FileStream) -> Vec<Vec<f32>> {
        std::iter::from_fn(|| stream.next_chunk()).collect()
    }

    #[test]
    fn header_is_read_without_decoding() {
        let path = temp_wav("info");
        write_ramp(&path, 44_100, 2, 24, false, 44_100 * 3);
        let info = audio_file_info(&path).unwrap();
        assert_eq!(info.duration_ms, 3000);
        assert_eq!((info.sample_rate, info.channels, info.bit_depth), (44_100, 2, 24));
        assert!(info.file_size_bytes > 44_100 * 3 * 6);
        assert!(info.name.ends_with("info.wav"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_48k_stereo_file_comes_out_unchanged_in_20ms_chunks() {
        let path = temp_wav("native");
        write_ramp(&path, 48_000, 2, 32, true, 48_000);
        let mut stream = FileStream::open(&path).unwrap();
        assert_eq!(stream.duration_ms(), 1000);
        let chunks = all_chunks(&mut stream);
        assert_eq!(chunks.len(), 50);
        assert!(chunks.iter().all(|c| c.len() == SAMPLES_PER_CHUNK));
        // Frame 960 (start of chunk 1) holds 0.5 * 960 / 48000 on the left.
        assert!((chunks[1][0] - 0.01).abs() < 1e-6, "{}", chunks[1][0]);
        assert!((chunks[1][1] + 0.01).abs() < 1e-6);
        assert!(stream.at_end());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn other_rates_and_channel_counts_become_48k_stereo_of_the_same_length() {
        for (rate, channels, bits, float) in [
            (44_100, 1, 16, false),
            (96_000, 2, 24, false),
            (22_050, 6, 8, false),
            (32_000, 2, 32, false),
            (48_000, 1, 32, true),
        ] {
            let path = temp_wav(&format!("{rate}-{channels}-{bits}"));
            write_ramp(&path, rate, channels, bits, float, rate * 2); // 2 seconds
            let mut stream = FileStream::open(&path).unwrap();
            let chunks = all_chunks(&mut stream);
            assert!(
                (99..=101).contains(&chunks.len()),
                "{rate} Hz {channels} ch: {} chunks for 2 s",
                chunks.len()
            );
            // Halfway through, the ramp is at about 0.25 (mono: on both sides).
            let mid = &chunks[50];
            let tolerance = if bits == 8 { 0.02 } else { 0.002 };
            assert!((mid[0] - 0.25).abs() < tolerance, "{rate} Hz {channels} ch left {}", mid[0]);
            let right = if channels == 1 { 0.25 } else { -0.25 };
            assert!((mid[1] - right).abs() < tolerance, "{rate} Hz {channels} ch right {}", mid[1]);
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn seeking_jumps_to_the_position() {
        let path = temp_wav("seek");
        write_ramp(&path, 44_100, 2, 16, false, 44_100 * 4);
        let mut stream = FileStream::open(&path).unwrap();
        stream.seek(3000).unwrap();
        assert!((stream.position_ms() as i64 - 3000).abs() <= 1, "{}", stream.position_ms());
        let chunk = stream.next_chunk().unwrap();
        // 3 s of 4 s: 0.5 * 0.75
        assert!((chunk[0] - 0.375).abs() < 0.002, "{}", chunk[0]);
        assert_eq!(all_chunks(&mut stream).len() + 1, 50); // the last second
        assert!(stream.at_end());

        // Back to the start after reaching the end
        stream.seek(0).unwrap();
        assert!(!stream.at_end());
        assert!(stream.next_chunk().unwrap()[0].abs() < 1e-3);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn position_advances_with_each_chunk() {
        let path = temp_wav("position");
        write_ramp(&path, 48_000, 2, 16, false, 48_000);
        let mut stream = FileStream::open(&path).unwrap();
        assert_eq!(stream.position_ms(), 0);
        for _ in 0..10 {
            stream.next_chunk();
        }
        assert!((stream.position_ms() as i64 - 200).abs() <= 1, "{}", stream.position_ms());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn corrupt_audio_files_are_refused_clearly() {
        let path = std::env::temp_dir().join(format!("syncspeaker-test-{}.mp3", std::process::id()));
        std::fs::write(&path, b"not a valid audio file").unwrap();
        let error = format!("{:#}", audio_file_info(&path).unwrap_err());
        assert!(error.contains("not a supported audio file"), "{error}");
        assert!(FileStream::open(&path).is_err());
        let _ = std::fs::remove_file(path);
    }
}
