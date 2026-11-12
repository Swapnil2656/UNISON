# Clock Synchronization Algorithm

## Problem

Every computer has its own clock. Even if two computers are set to the same time, their hardware oscillators drift at different rates. Without continuous synchronization, playback on different machines will slowly drift apart.

## Four-Timestamp Exchange

SyncSpeaker uses a protocol similar to NTP's basic algorithm:

```
    Client                   Host
      │                       │
      │──── SyncRequest ─────►│  T1 = client send time    (client clock)
      │                       │  T2 = host receive time   (host clock)
      │                       │
      │◄─── SyncResponse ─────│  T3 = host send time      (host clock)
      │                       │
      T4 = client receive time   (client clock)
```

The client starts every exchange, so each client measures its own offset and the host keeps no per-client state.

### Calculations

```
Round Trip Time (RTT):
  RTT = (T4 - T1) - (T3 - T2)

Clock Offset:
  offset = ((T2 - T1) + (T3 - T4)) / 2
```

The offset is **host clock minus client clock**: positive means the host's clock is ahead. A chunk stamped `T` on the host's clock is therefore due at

```
local_time = T - offset
```

on the client. (Getting this sign wrong does not cancel out: it doubles the error, so two clocks 40 ms apart play 80 ms apart.)

## Filtering

A single measurement is unreliable due to network jitter. SyncSpeaker uses:

### 1. Sliding Window
Maintain the last N measurements (default: 20).

### 2. Outlier Rejection
Discard measurements where RTT exceeds `median_rtt * 2.0`. High RTT indicates network congestion that skews the offset calculation.

### 3. Weighted Median
From the remaining measurements, compute the weighted median of offsets, weighted by `1/RTT` (lower RTT = higher weight = more trustworthy).

### 4. Exponential Moving Average
Apply EMA smoothing to the filtered offset:

```
smoothed_offset = α * new_offset + (1 - α) * smoothed_offset
```

Where `α = 0.1` provides a good balance between responsiveness and stability.

## Drift Detection

Clock drift is the rate at which the offset changes over time:

```
drift_rate = Δoffset / Δtime   (ms/s)
```

Measured over a sliding window of recent offset values. Typical drift rates are 0.01–0.1 ms/s.

## Playout

Every device — the host included — runs the same two steps:

1. **Release on time.** A scheduler checks every 2 ms for chunks whose timestamp has come due on the local clock and hands them to the player. A chunk that is already more than 60 ms late is discarded: playing it would leave that device permanently behind the others.
2. **Hold the level.** The player keeps 40 ms of audio queued and resamples by up to ±1% to hold that level. The sound card's clock and the stream's clock never run at exactly the same rate; this is what absorbs the difference, and it is the drift correction.

Because audio enters the queue on schedule and the queue is held at a fixed depth, it leaves the speaker a fixed time after its timestamp, on every device.

What this cannot see is delay added after the sound card: Bluetooth speakers and TVs add tens to hundreds of milliseconds. Each client has a manual timing adjustment (±250 ms) for that.

## Synchronization States

| State | Condition | Action |
|-------|-----------|--------|
| `Unsynchronized` | No measurements yet | Buffer audio, do not play |
| `Synchronizing` | < 5 measurements | Buffer audio, do not play |
| `Synchronized` | ≥ 5 valid measurements, offset stable | Play audio |
| `Drifting` | Drift rate > 0.5 ms/s | Increase correction rate |
| `Lost` | No sync response for > 5 seconds | Pause playback, retry |

## Sync Interval

| State | Interval |
|-------|----------|
| Initial synchronization | 100ms |
| Synchronized (stable) | 1000ms |
| Drifting | 250ms |
| After reconnect | 100ms (then back to 1000ms) |

## Precision Target

The end-to-end test (`crates/engine/tests/sync.rs`) runs a host and a client whose clocks differ by up to several seconds over a local connection and checks that both release every chunk within a few milliseconds of its timestamp and of each other. On real hardware, add the difference in output latency between the two sound devices, which is what the manual adjustment is for.
