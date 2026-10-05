# SyncSpeaker Binary Protocol — Version 1

## Overview

All SyncSpeaker communication uses a binary protocol over TCP. Every message begins with a fixed header followed by a type-specific payload.

## Message Frame

```
┌──────────┬──────────┬──────────┬──────────────────────┐
│  Magic   │ Version  │  Type    │  Payload Length       │
│  2 bytes │  1 byte  │  1 byte  │  4 bytes (u32 LE)     │
├──────────┴──────────┴──────────┴──────────────────────┤
│                    Payload                             │
│                 (variable length)                      │
└───────────────────────────────────────────────────────┘
```

### Header Fields

| Field | Type | Description |
|-------|------|-------------|
| Magic | `[u8; 2]` | `0x53 0x53` ("SS" for SyncSpeaker) |
| Version | `u8` | Protocol version (currently `1`) |
| Type | `u8` | Message type identifier |
| Payload Length | `u32` (little-endian) | Length of the payload in bytes |

Total header size: **8 bytes**

## Message Types

| Type ID | Name | Direction | Description |
|---------|------|-----------|-------------|
| `0x01` | `Hello` | Client → Host | Initial connection handshake |
| `0x02` | `Welcome` | Host → Client | Handshake response with stream info |
| `0x03` | `SyncRequest` | Either → Either | Clock synchronization request |
| `0x04` | `SyncResponse` | Either → Either | Clock synchronization response |
| `0x10` | `StreamInfo` | Host → Client | Audio stream metadata |
| `0x11` | `AudioData` | Host → Client | Timestamped audio chunk |
| `0x20` | `Play` | Host → Client | Start/resume playback |
| `0x21` | `Pause` | Host → Client | Pause playback |
| `0x22` | `Stop` | Host → Client | Stop playback |
| `0x23` | `Seek` | Host → Client | Seek to position |
| `0x24` | `Volume` | Host ↔ Client | Set volume level |
| `0x30` | `Heartbeat` | Either → Either | Keepalive |
| `0x31` | `Disconnect` | Either → Either | Graceful disconnect |
| `0xFF` | `Error` | Either → Either | Error notification |

## Message Payloads

### Hello (0x01)

```
┌──────────────┬──────────────┬──────────────┬──────────────┐
│ Device ID    │ Name Length  │ Device Name  │ Platform     │
│ 16 bytes     │ 1 byte      │ variable     │ 1 byte       │
│ (UUID)       │             │ (UTF-8)      │              │
└──────────────┴──────────────┴──────────────┴──────────────┘
```

Platform values: `0x01` = macOS, `0x02` = Windows, `0x03` = Linux

### Welcome (0x02)

```
┌──────────────┬──────────────┬──────────────┬──────────────┐
│ Session ID   │ Sample Rate  │ Channels     │ Codec        │
│ 16 bytes     │ 4 bytes u32  │ 1 byte       │ 1 byte       │
│ (UUID)       │              │              │              │
└──────────────┴──────────────┴──────────────┴──────────────┘
```

Codec values: `0x01` = PCM f32, `0x02` = Opus

### SyncRequest (0x03)

```
┌──────────────┬──────────────┐
│ T1           │ Sequence     │
│ 8 bytes u64  │ 4 bytes u32  │
│ (nanos)      │              │
└──────────────┴──────────────┘
```

### SyncResponse (0x04)

```
┌──────────────┬──────────────┬──────────────┬──────────────┐
│ T1           │ T2           │ T3           │ Sequence     │
│ 8 bytes u64  │ 8 bytes u64  │ 8 bytes u64  │ 4 bytes u32  │
│ (nanos)      │ (nanos)      │ (nanos)      │              │
└──────────────┴──────────────┴──────────────┴──────────────┘
```

### AudioData (0x11)

```
┌──────────────┬──────────────┬──────────────┬──────────────┬──────────────┐
│ Stream ID    │ Sequence     │ Timestamp    │ Payload Len  │ PCM Data     │
│ 4 bytes u32  │ 4 bytes u32  │ 8 bytes u64  │ 4 bytes u32  │ variable     │
│              │              │ (nanos)      │              │ (f32 LE)     │
└──────────────┴──────────────┴──────────────┴──────────────┴──────────────┘
```

### Volume (0x24)

```
┌──────────────┐
│ Volume       │
│ 4 bytes f32  │
│ (0.0 - 1.0)  │
└──────────────┘
```

### Heartbeat (0x30)

```
┌──────────────┐
│ Timestamp    │
│ 8 bytes u64  │
│ (nanos)      │
└──────────────┘
```

## Versioning

- Clients MUST send their protocol version in the Hello message header.
- Hosts MUST reject clients with unsupported protocol versions by sending an Error message with code `0x01` (version mismatch).
- The protocol version is incremented when breaking changes are made to message formats.

## Byte Order

All multi-byte integers are **little-endian**.

## Maximum Message Size

No single message payload may exceed **65536 bytes** (64 KiB). Messages exceeding this limit MUST be rejected.

At 48kHz stereo f32, a 20ms audio chunk is 7680 bytes — well within this limit.
