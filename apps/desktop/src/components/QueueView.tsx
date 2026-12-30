import React, { useEffect, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Bluetooth,
  BookmarkPlus,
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
import { formatTime, musicSourceLabel, useAppStore } from "../store/useAppStore";
import { AddTrackModal } from "./AddTrackModal";
import { SavePlaylistModal } from "./SavePlaylistModal";

export const QueueView: React.FC = () => {
  const {
    status,
    queue,
    outputDevices,
    musicApps,
    busy,
    addMusicTrackToQueue,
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
  }, [refreshMusicApps]);

  const [showAddModal, setShowAddModal] = useState(false);
  const [showSavePlaylist, setShowSavePlaylist] = useState(false);
  const mode = status?.mode ?? "idle";
  const inSession = mode === "host" || mode === "client";
  const currentOutput = status?.host?.output_device ?? status?.client?.output_device;
  const bluetoothDevices = outputDevices.filter((d) => d.is_bluetooth);

  return (
    <div className="flex flex-col gap-5 px-6 pt-10 pb-6 bg-transparent flex-1 animate-view-in">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-[22px] font-semibold tracking-tight text-white">Collaborative Queue</h2>
          <p className="text-[12.5px] text-white/55 mt-0.5">
            Queue songs from Spotify, Apple Music, or YouTube Music — no local files needed.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => queuePrev()}
            disabled={queue.items.length === 0}
            className="lg-btn h-9 w-9 rounded-full flex items-center justify-center"
            title="Previous track"
          >
            <SkipBack className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => queueNext()}
            disabled={queue.items.length === 0}
            className="lg-btn h-9 w-9 rounded-full flex items-center justify-center"
            title="Next track"
          >
            <SkipForward className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => queueClear()}
            disabled={queue.items.length === 0}
            className="lg-btn-danger h-9 px-3.5 rounded-full text-[12px] font-medium flex items-center gap-1.5"
          >
            <Trash2 className="w-3.5 h-3.5" />
            Clear
          </button>
        </div>
      </div>

      {/* Bluetooth Ecosystem Quick Switcher */}
      {bluetoothDevices.length > 0 && (
        <div className="lg-panel rounded-[22px] p-4 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 min-w-0">
            <span className="w-8 h-8 rounded-full lg-tint-emerald flex items-center justify-center shrink-0">
              <Bluetooth className="w-4 h-4 text-[#22e58b]" />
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
          <div className="py-12 flex flex-col items-center justify-center gap-3 text-center">
            <ListMusic className="w-8 h-8 text-white/25" />
            <div className="text-[14px] font-medium text-white/75">Queue is empty</div>
            <div className="text-[12px] text-white/45 max-w-sm">
              Add songs directly from Spotify, Apple Music, YouTube Music, or paste a track link.
            </div>
            <button
              type="button"
              onClick={() => setShowAddModal(true)}
              disabled={busy === "queue"}
              className="lg-btn-accent mt-1 h-9 px-5 text-[12.5px] font-semibold flex items-center gap-1.5"
            >
              <Plus className="w-4 h-4" />
              Add Track
            </button>
          </div>
        ) : (
          <>
            {queue.items.map((item, idx) => {
            const isCurrent = queue.current_id === item.id;
            return (
              <div
                key={item.id}
                className={`rounded-[16px] px-3.5 py-2.5 flex items-center gap-3 transition-all ${
                  isCurrent ? "bg-[#111111] border border-[#22e58b] text-white" : "lg-card text-white/88 hover:bg-white/[0.06]"
                }`}
              >
                <span className="font-mono text-[10.5px] text-white/35 tabular w-5 text-center shrink-0">
                  {String(idx + 1).padStart(2, "0")}
                </span>
                <button
                  type="button"
                  onClick={() => queueJump(item.id)}
                  className="w-8 h-8 rounded-full lg-btn flex items-center justify-center shrink-0"
                  title="Play this track now"
                >
                  {isCurrent ? <Disc3 className="w-4 h-4 text-[#22e58b] animate-spin" /> : <Play className="w-3.5 h-3.5 ml-0.5" />}
                </button>

                <div className="min-w-0 flex-1">
                  <div className="text-[13.5px] font-semibold truncate">{item.title}</div>
                  <div className="text-[11px] text-white/55 flex items-center gap-2 truncate">
                    <span>Added by {item.added_by}</span>
                    <span className="text-white/25">•</span>
                    <span className="uppercase font-mono text-[10px] tracking-wider">
                      {musicSourceLabel(item.source)}
                    </span>
                  </div>
                </div>

                {item.duration_ms > 0 && (
                  <span className="font-mono text-[11.5px] text-white/60 tabular shrink-0">
                    {formatTime(item.duration_ms)}
                  </span>
                )}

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
          })}
            <div className="pt-2 flex flex-wrap items-center justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowSavePlaylist(true)}
                className="lg-btn h-9 px-4 text-[12px] font-medium flex items-center gap-1.5"
                title="Save this queue as a playlist or share it in Community"
              >
                <BookmarkPlus className="w-4 h-4 text-[#22e58b]" />
                Save Playlist
              </button>
              <button
                type="button"
                onClick={() => setShowAddModal(true)}
                disabled={busy === "queue"}
                className="lg-btn-accent h-9 px-4 text-[12.5px] font-semibold flex items-center gap-1.5"
              >
                <Plus className="w-4 h-4" />
                Add Track
              </button>
            </div>
          </>
        )}
      </div>

      {/* Connected Music Apps (macOS Spotify / Apple Music) */}
      <div className="lg-panel rounded-[24px] p-4 flex flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Music className="w-4 h-4 text-[#22e58b]" />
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
          Queue tracks directly from Spotify, Apple Music, or YouTube Music. Clicking play on any queued song launches it inside your music app while Unison shares the sound in sync across every connected device.
        </p>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {musicApps.map((app) => (
            <div key={app.app_name} className="lg-card rounded-[18px] p-3.5 flex items-center justify-between gap-3">
              <div className="flex items-center gap-3 min-w-0">
                {app.artwork_url && (
                  <img
                    src={app.artwork_url}
                    alt={app.title ?? app.app_name}
                    className="w-10 h-10 rounded-[10px] object-cover shrink-0 border border-white/10"
                  />
                )}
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
              </div>

              {app.running && (
                <div className="flex items-center gap-1 shrink-0">
                  {app.title && (() => {
                    const queueUri =
                      app.track_uri ||
                      (app.app_name === "Spotify"
                        ? `spotify:search:${encodeURIComponent(`${app.title ?? ""} ${app.artist ?? ""}`.trim())}`
                        : "");
                    return (
                      <button
                        type="button"
                        disabled={busy === "queue" || !queueUri}
                        onClick={() =>
                          addMusicTrackToQueue({
                            title: app.title ?? app.app_name,
                            artist: app.artist,
                            source: app.app_name === "Spotify" ? "spotify" : "apple_music",
                            uri: queueUri,
                            duration_ms: app.duration_ms ?? 0,
                          })
                        }
                        className="h-7 px-2.5 bg-[#22e58b] text-black font-mono text-[10px] font-bold uppercase flex items-center gap-1 mr-1 hover:brightness-105 disabled:opacity-40"
                        title={
                          queueUri
                            ? "Add this playing track to the queue"
                            : "Could not resolve a playable Apple Music link for this track yet — try Refresh."
                        }
                      >
                        <Plus className="w-3 h-3" />
                        Queue
                      </button>
                    );
                  })()}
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

      {showAddModal && <AddTrackModal onClose={() => setShowAddModal(false)} />}
      {showSavePlaylist && <SavePlaylistModal onClose={() => setShowSavePlaylist(false)} />}
    </div>
  );
};
