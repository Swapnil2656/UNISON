# Clock Synchronization Algorithm

## Problem

Every computer has its own clock. Even if two computers are set to the same time, their hardware oscillators drift at different rates. Without continuous synchronization, playback on different machines will slowly drift apart.

## Four-Timestamp Exchange

SyncSpeaker uses a protocol similar to NTP's basic algorithm:

```
    Host                    Client
      │                       │
      │──── SyncRequest ─────►│  T1 = host send time
      │                       │  T2 = client receive time
      │                       │
      │◄─── SyncResponse ────│  T3 = client send time
      │                       │
      T4 = host receive time  │
```

### Calculations

```
Round Trip Time (RTT):
  RTT = (T4 - T1) - (T3 - T2)

Clock Offset:
  offset = ((T2 - T1) + (T3 - T4)) / 2
```

The offset represents how far the client's clock is ahead of (positive) or behind (negative) the host's clock.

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

## Drift Correction

When drift is detected, the client adjusts its playback rate:

### Sample-Level Correction
At 48kHz, one sample = ~0.02ms. To correct drift:
- **Positive drift** (client clock running fast): periodically duplicate a sample
- **Negative drift** (client clock running slow): periodically drop a sample

The correction interval is:

```
correction_interval = 1 / (drift_rate * sample_rate / 1000)
```

For a drift of 0.05 ms/s at 48kHz:
```
correction_interval = 1 / (0.05 * 48 / 1000) = 1 / 0.0024 = 416 samples
```

So every 416 samples (~8.7ms), one sample is added or removed. This is inaudible.

## Synchronization States

| State | Condition | Action |
|-------|-----------|--------|
| `Unsynchronized` | No measurements yet | Do not play audio |
| `Synchronizing` | < 5 valid measurements | Buffer audio, do not play |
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

SyncSpeaker targets synchronization accuracy of **< 1ms** under normal LAN conditions. The diagnostic screen displays real-time offset, RTT, and drift measurements.
