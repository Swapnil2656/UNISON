import React, { useEffect } from "react";
import {
  ArrowDown,
  ArrowUp,
  Bluetooth,
  Disc3,
  ListMusic,
  Music,
  Pause,
  Play,
  Plus,
  RefreshCw,
  SkipBack,
  SkipForward,
  Trash2,
} from "lucide-react";
import { formatTime, useAppStore } from "../store/useAppStore";

export const QueueView: React.FC = () => {
  const {
    status,
    queue,
    outputDevices,
    musicApps,
    busy,
    addToQueue,
    removeFromQueue,
    moveInQueue,
    queueNext,
    queuePrev,
    queueJump,
    queueClear,
    setOutput,
    refreshMusicApps,
    controlMusicApp,
  } = useAppStore();

  useEffect(() => {
    refreshMusicApps();
    const timer = setInterval(refreshMusicApps, 4000);
    return () => clearInterval(timer);
  }, [refreshMusicApps]);

  const mode = status?.mode ?? "idle";
  const inSession = mode === "host" || mode === "client";
  const currentOutput = status?.host?.output_device ?? status?.client?.output_device;
  const bluetoothDevices = outputDevices.filter((d) => d.is_bluetooth);

  return (
    <div className="flex flex-col gap-5 animate-view-in">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-[22px] font-semibold tracking-tight text-white">Collaborative Queue</h2>
          <p className="text-[12.5px] text-white/55 mt-0.5">
            Everyone in this session can add WAV, MP3, FLAC, OGG, M4A, or AAC tracks — or drag &amp; drop them anywhere.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => queuePrev()}
            disabled={!inSession || queue.items.length === 0}
            className="lg-btn h-9 w-9 rounded-full flex items-center justify-center"
            title="Previous track"
          >
            <SkipBack className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => queueNext()}
            disabled={!inSession || queue.items.length === 0}
            className="lg-btn h-9 w-9 rounded-full flex items-center justify-center"
            title="Next track"
          >
            <SkipForward className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => queueClear()}
            disabled={!inSession || queue.items.length === 0}
            className="lg-btn-danger h-9 px-3.5 rounded-full text-[12px] font-medium flex items-center gap-1.5"
          >
            <Trash2 className="w-3.5 h-3.5" />
            Clear
          </button>
          <button
            type="button"
            onClick={() => addToQueue()}
            disabled={!inSession || busy === "queue"}
            className="lg-btn-primary h-9 px-4 rounded-full text-[12.5px] font-semibold flex items-center gap-1.5"
          >
            <Plus className="w-4 h-4" />
            {busy === "queue" ? "Adding…" : "Add Track"}
          </button>
        </div>
      </div>

      {/* Bluetooth Ecosystem Quick Switcher */}
      {bluetoothDevices.length > 0 && (
        <div className="lg-panel rounded-[22px] p-4 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 min-w-0">
            <span className="w-8 h-8 rounded-full lg-tint-emerald flex items-center justify-center shrink-0">
              <Bluetooth className="w-4 h-4 text-cyan-200" />
            </span>
            <div className="min-w-0">
              <div className="text-[13px] font-semibold text-white">Bluetooth Speaker Detected</div>
              <div className="text-[11.5px] text-white/52">
                Switch output without interrupting your session or queue.
              </div>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {bluetoothDevices.map((dev) => {
              const active = currentOutput === dev.name;
              return (
                <button
                  key={dev.id}
                  type="button"
                  disabled={!inSession || busy === "output"}
                  onClick={() => setOutput(dev.name)}
                  className={`h-8 px-3.5 rounded-full text-[12px] font-medium flex items-center gap-1.5 transition-all ${
                    active ? "lg-tint-emerald text-emerald-100" : "lg-btn text-white/85"
                  }`}
                  title={
                    dev.suggested_delay_ms
                      ? `Bluetooth speaker (typical ~${dev.suggested_delay_ms} ms buffer latency)`
                      : "Switch output to this Bluetooth speaker"
                  }
                >
                  <Bluetooth className="w-3.5 h-3.5" />
                  <span>{dev.name}</span>
                  {active && <span className="text-[10px] opacity-80">· Active</span>}
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* Track List */}
      <div className="lg-panel rounded-[24px] p-4 flex flex-col gap-2">
        {queue.items.length === 0 ? (
          <div className="py-12 flex flex-col items-center justify-center gap-2 text-center">
            <ListMusic className="w-8 h-8 text-white/25" />
            <div className="text-[14px] font-medium text-white/75">Queue is empty</div>
            <div className="text-[12px] text-white/45 max-w-sm">
              {inSession
                ? "Click Add Track or drop WAV, MP3, FLAC, OGG, M4A, or AAC files onto the window. Both host and guests can queue songs."
                : "Host or join a session to start building a shared queue together."}
            </div>
          </div>
        ) : (
          queue.items.map((item, idx) => {
            const isCurrent = queue.current_id === item.id;
            return (
              <div
                key={item.id}
                className={`rounded-[16px] px-3.5 py-2.5 flex items-center gap-3 transition-all ${
                  isCurrent ? "lg-active-pill text-white" : "lg-card text-white/88 hover:bg-white/[0.06]"
                }`}
              >
                <button
                  type="button"
                  onClick={() => queueJump(item.id)}
                  className="w-8 h-8 rounded-full lg-btn flex items-center justify-center shrink-0"
                  title="Play this track now"
                >
                  {isCurrent ? <Disc3 className="w-4 h-4 text-cyan-200 animate-spin" /> : <Play className="w-3.5 h-3.5 ml-0.5" />}
                </button>

                <div className="min-w-0 flex-1">
                  <div className="text-[13.5px] font-semibold truncate">{item.title}</div>
                  <div className="text-[11px] text-white/55 flex items-center gap-2 truncate">
                    <span>Added by {item.added_by}</span>
                    <span className="text-white/25">•</span>
                    <span className="uppercase font-mono text-[10px] tracking-wider">
                      {item.source === "upload" ? "Shared" : item.source}
                    </span>
                  </div>
                </div>

                <span className="font-mono text-[11.5px] text-white/60 tabular shrink-0">
                  {formatTime(item.duration_ms)}
                </span>

                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    disabled={idx === 0}
                    onClick={() => moveInQueue(idx, idx - 1)}
                    className="lg-btn h-7 w-7 rounded-full flex items-center justify-center"
                    title="Move up"
                  >
                    <ArrowUp className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    disabled={idx === queue.items.length - 1}
                    onClick={() => moveInQueue(idx, idx + 1)}
                    className="lg-btn h-7 w-7 rounded-full flex items-center justify-center"
                    title="Move down"
                  >
                    <ArrowDown className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => removeFromQueue(item.id)}
                    className="lg-btn-danger h-7 w-7 rounded-full flex items-center justify-center"
                    title="Remove from queue"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* Connected Music Apps (macOS Spotify / Apple Music) */}
      <div className="lg-panel rounded-[24px] p-4 flex flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Music className="w-4 h-4 text-indigo-300" />
            <h3 className="text-[14px] font-semibold text-white">Connected Music Apps</h3>
          </div>
          <button
            type="button"
            onClick={() => refreshMusicApps()}
            className="lg-btn h-7 px-3 rounded-full text-[11px] font-medium flex items-center gap-1.5"
          >
            <RefreshCw className="w-3 h-3" />
            Refresh
          </button>
        </div>

        <p className="text-[11.5px] text-white/48 leading-relaxed">
          Streaming tracks from Spotify and Apple Music are DRM-protected, so they can’t be copied into the file queue—use
          <strong className="text-white/70 font-medium"> Share this computer’s sound</strong> to broadcast them in sync and control playback right here.
        </p>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {musicApps.map((app) => (
            <div key={app.app_name} className="lg-card rounded-[18px] p-3.5 flex items-center justify-between gap-3">
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span
                    className={`w-2 h-2 rounded-full ${
                      app.playing ? "bg-emerald-300" : app.running ? "bg-amber-300" : "bg-white/25"
                    }`}
                  />
                  <span className="text-[13px] font-semibold text-white">{app.app_name}</span>
                  <span className="text-[10.5px] text-white/45">
                    {app.playing ? "Playing" : app.running ? "Paused" : "Not running"}
                  </span>
                </div>
                <div className="text-[11.5px] text-white/62 truncate mt-1">
                  {app.title
                    ? `${app.title}${app.artist ? ` — ${app.artist}` : ""}`
                    : "No active track"}
                </div>
              </div>

              {app.running && (
                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    onClick={() => controlMusicApp(app.app_name, "prev")}
                    className="lg-btn h-7 w-7 rounded-full flex items-center justify-center"
                    title="Previous"
                  >
                    <SkipBack className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => controlMusicApp(app.app_name, "play_pause")}
                    className="lg-btn h-7 w-7 rounded-full flex items-center justify-center"
                    title="Play / Pause"
                  >
                    {app.playing ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5 ml-0.5" />}
                  </button>
                  <button
                    type="button"
                    onClick={() => controlMusicApp(app.app_name, "next")}
                    className="lg-btn h-7 w-7 rounded-full flex items-center justify-center"
                    title="Next"
                  >
                    <SkipForward className="w-3.5 h-3.5" />
                  </button>
                </div>
              )}
            </div>
          ))}
          {musicApps.length === 0 && (
            <div className="text-[12px] text-white/45">No supported music app integrations detected on this platform yet.</div>
          )}
        </div>
      </div>
    </div>
  );
};
