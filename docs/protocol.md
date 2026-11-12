# SyncSpeaker Binary Protocol — Version 2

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
| Version | `u8` | Protocol version (currently `2`) |
| Type | `u8` | Message type identifier |
| Payload Length | `u32` (little-endian) | Length of the payload in bytes |

Total header size: **8 bytes**

## Connecting

A client finds the host by its session code (see "Finding the host" below), opens a TCP connection to port **4953**, and then:

```
    Host                        Client
      │◄──────── TCP connect ───────│
      │───────── Welcome ──────────►│  host speaks first
      │◄──────── Hello (code) ──────│
      │───────── StreamInfo ───────►│  code accepted, audio follows
      │     or   Error (0x05) ─────►│  wrong code, connection closed
```

The host sends `Welcome` as soon as the connection is accepted. A client waits for it before sending anything, so it never introduces itself to something that is not a SyncSpeaker host. Either side gives up if the other is silent for 5 seconds.

After `StreamInfo`, the host sends `AudioData` continuously and answers every `SyncRequest` with a `SyncResponse`.

### Finding the host

The host advertises the mDNS/Bonjour service `_syncspeaker._tcp.local.` with the instance name `SyncSpeaker-<code>` and these TXT records:

| Key | Value |
|-----|-------|
| `code` | The session code (4–8 digits) |
| `name` | Display name of the host computer |
| `ver` | Protocol version |

A client browses for that service type and connects to the instance whose `code` matches what the user typed.

mDNS is multicast, and many routers and host firewalls drop it. If no answer arrives within about 1.2 seconds the client also **scans**: it opens a TCP connection to port 4953 at every address of its own private subnet (at most the 254 addresses of the /24 it is in), all at once, and runs the handshake with the code on each one that answers. Addresses with nothing listening fail immediately, a host with a different code answers with an error, and the host with the right code accepts. Only ordinary outbound TCP is needed, which is what already works whenever `CODE@ADDRESS` works.

If neither finds a host and the code is a valid port number, the client tries `bore.pub:<code>`, where a host that enabled the internet option listens.

## Message Types

| Type ID | Name | Direction | Description |
|---------|------|-----------|-------------|
| `0x01` | `Hello` | Client → Host | Client introduction with the session code |
| `0x02` | `Welcome` | Host → Client | Banner sent as soon as a client connects |
| `0x03` | `SyncRequest` | Client → Host | Clock synchronization request |
| `0x04` | `SyncResponse` | Host → Client | Clock synchronization response |
| `0x10` | `StreamInfo` | Host → Client | Session accepted; audio stream metadata (JSON) |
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
┌───────────┬─────────────┬─────────────┬──────────┬─────────────┬──────────────┐
│ Device ID │ Name Length │ Device Name │ Platform │ Code Length │ Session Code │
│ 16 bytes  │ 1 byte      │ variable    │ 1 byte   │ 1 byte      │ variable     │
│ (UUID)    │             │ (UTF-8)     │          │             │ (ASCII)      │
└───────────┴─────────────┴─────────────┴──────────┴─────────────┴──────────────┘
```

Platform values: `0x01` = macOS, `0x02` = Windows, `0x03` = Linux

Names longer than 255 bytes are truncated at a character boundary. The host compares the session code with its own and answers with `Error` code `0x05` if they differ.

### Welcome (0x02)

```
┌──────────────┬──────────────┬──────────────┬──────────────┐
│ Session ID   │ Sample Rate  │ Channels     │ Codec        │
│ 16 bytes     │ 4 bytes u32  │ 2 bytes u16  │ 1 byte       │
│ (UUID)       │              │              │              │
└──────────────┴──────────────┴──────────────┴──────────────┘
```

Codec values: `0x01` = PCM f32, `0x02` = Opus

### SyncRequest (0x03)

```
┌──────────────────┐
│ Client Send Time │
│ 8 bytes u64      │
│ (nanos)          │
└──────────────────┘
```

All times are nanoseconds since the Unix epoch on the sender's own clock.

### SyncResponse (0x04)

```
┌──────────────────┬──────────────────┬──────────────────┐
│ Client Send Time │ Host Recv Time   │ Host Send Time   │
│ 8 bytes u64      │ 8 bytes u64      │ 8 bytes u64      │
│ (echoed)         │ (host clock)     │ (host clock)     │
└──────────────────┴──────────────────┴──────────────────┘
```

### AudioData (0x11)

```
┌──────────────┬──────────────┬──────────────┬──────────────┬──────────────┐
│ Stream ID    │ Sequence     │ Timestamp    │ Payload Len  │ PCM Data     │
│ 4 bytes u32  │ 4 bytes u32  │ 8 bytes u64  │ 4 bytes u32  │ variable     │
│              │              │ (nanos)      │              │ (f32 LE)     │
└──────────────┴──────────────┴──────────────┴──────────────┴──────────────┘
```

`StreamInfo` is JSON. Besides the stream format it carries `host_name`, the host computer's display name; it is optional, so hosts that do not send it are still accepted.

`Timestamp` is the moment, on the host's clock, at which the first sample of the chunk must be heard. The host stamps each chunk 500 ms after it was captured.

### Error (0xFF)

```
┌──────────┬────────────────┬──────────────┐
│ Code     │ Message Length │ Message      │
│ 1 byte   │ 2 bytes u16    │ variable     │
│          │                │ (UTF-8)      │
└──────────┴────────────────┴──────────────┘
```

Codes: `0x01` version mismatch, `0x02` unsupported codec, `0x03` stream not found, `0x04` internal error, `0x05` wrong session code.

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

- Every message header carries the sender's protocol version.
- A message with a different version is rejected by the receiver. Because the host speaks first, a client with a different version sees this on the `Welcome` banner and reports that both computers need the same app version.
- The protocol version is incremented when breaking changes are made to message formats.
- Version 2 added the session code to `Hello` and made the host send `Welcome` first.

## Byte Order

All multi-byte integers are **little-endian**.

## Maximum Message Size

No single message payload may exceed **65536 bytes** (64 KiB). Messages exceeding this limit MUST be rejected.

At 48kHz stereo f32, a 20ms audio chunk is 7680 bytes of samples plus a 20-byte packet header — well within this limit.
