# Audio Pipeline

## Overview

The audio pipeline handles all stages from reading an audio file to rendering samples through the operating system's native audio API.

## Host Pipeline

```
┌─────────────────┐
│   Audio Source   │  WAV file (Phase 1)
└────────┬────────┘
         │  Raw file bytes
         ▼
┌─────────────────┐
│   WAV Decoder   │  Parse RIFF/WAV header, extract PCM
└────────┬────────┘
         │  PCM samples (f32, 48kHz, stereo)
         ▼
┌─────────────────┐
│    Chunker      │  Split into 20ms chunks (960 frames)
└────────┬────────┘
         │  Vec<f32> per chunk
         ▼
┌─────────────────┐
│  Timestamp Gen  │  Attach monotonic host timestamp
└────────┬────────┘
         │  AudioPacket { timestamp, samples }
         ▼
┌─────────────────┐
│   Serializer    │  Convert to wire format
└────────┬────────┘
         │  Bytes
         ▼
┌─────────────────┐
│   TCP Server    │  Send to all connected clients
└─────────────────┘
```

## Client Pipeline

```
┌─────────────────┐
│   TCP Client    │  Receive bytes from host
└────────┬────────┘
         │  Bytes
         ▼
┌─────────────────┐
│  Deserializer   │  Parse wire format
└────────┬────────┘
         │  AudioPacket { timestamp, samples }
         ▼
┌─────────────────┐
│  Jitter Buffer  │  Store packets sorted by timestamp
└────────┬────────┘
         │  Packets available for playback
         ▼
┌─────────────────┐
│   Playback      │  Map host timestamp → local time
│   Scheduler     │  using clock offset
└────────┬────────┘
         │  Samples ready for rendering
         ▼
┌─────────────────┐
│  Drift Correct  │  Add/remove samples as needed
└────────┬────────┘
         │  Corrected samples
         ▼
┌─────────────────┐
│  Audio Backend  │  Core Audio / WASAPI / PipeWire
└─────────────────┘
```

## Audio Format

### PCM Format (Phase 1)
| Parameter | Value |
|-----------|-------|
| Sample Rate | 48000 Hz |
| Channels | 2 (stereo) |
| Sample Format | f32 (32-bit IEEE 754 float) |
| Range | -1.0 to +1.0 |
| Byte Order | Little-endian |

### Chunk Parameters
| Parameter | Value |
|-----------|-------|
| Chunk Duration | 20 ms |
| Frames per Chunk | 960 |
| Samples per Chunk | 1920 (960 × 2 channels) |
| Bytes per Chunk | 7680 (1920 × 4 bytes) |

### Why 20ms chunks?
- Small enough for low latency
- Large enough to avoid excessive overhead
- Standard size used in many audio systems (including Opus)
- At 48kHz: 960 frames = clean integer

## Jitter Buffer

### Design
The jitter buffer is a sorted ring buffer of audio chunks indexed by timestamp.

### Parameters
| Parameter | Default | Range |
|-----------|---------|-------|
| Target Latency | 150ms | 50–500ms |
| Maximum Size | 500ms | — |
| Underrun Threshold | 40ms | — |

### States
- **Filling**: Buffer is below target, not yet playing
- **Normal**: Buffer at target level, playing smoothly
- **Low**: Buffer below underrun threshold, at risk
- **Overrun**: Buffer exceeded maximum, dropping old packets

### Recovery
| Event | Action |
|-------|--------|
| Underrun | Insert silence, log warning |
| Overrun | Drop oldest unplayed chunks |
| Gap in sequence | Insert silence for missing chunk |
| Late packet (past deadline) | Drop, log warning |

## Audio Backend Trait

```rust
pub trait AudioBackend: Send {
    /// Open the audio device with the given configuration
    fn open(&mut self, config: AudioConfig) -> Result<()>;
    
    /// Start the audio stream (begins calling the callback)
    fn start(&mut self) -> Result<()>;
    
    /// Stop the audio stream
    fn stop(&mut self) -> Result<()>;
    
    /// Get the reported output latency of the audio device
    fn latency(&self) -> Duration;
    
    /// Close the audio device
    fn close(&mut self) -> Result<()>;
}
```

The actual implementation uses `cpal`'s callback model: the audio device calls back into our code requesting samples. The playback scheduler responds to these callbacks by pulling the appropriate samples from the jitter buffer based on the current synchronized time.

## Platform-Specific Notes

### macOS (Core Audio via cpal)
- Default output device selected automatically
- Low-latency mode available via `kAudioDevicePropertyBufferFrameSize`
- Typical device latency: 5–15ms

### Windows (WASAPI via cpal) — Future
- Exclusive mode for lowest latency
- Shared mode for compatibility
- Typical device latency: 10–30ms

### Linux (PipeWire/ALSA via cpal) — Future
- PipeWire preferred for modern systems
- ALSA fallback
- Typical device latency: 5–20ms
