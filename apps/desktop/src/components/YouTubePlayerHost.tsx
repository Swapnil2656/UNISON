import React, { useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp, ExternalLink, X } from "lucide-react";
import * as api from "../lib/api";
import { registerYtController } from "../lib/ytController";
import { useAppStore } from "../store/useAppStore";

const YT_EMBED_ORIGIN = "http://127.0.0.1:43822";

export const YouTubePlayerHost: React.FC = () => {
  const ytPlayer = useAppStore((s) => s.ytPlayer);
  const setYtPlayer = useAppStore((s) => s.setYtPlayer);
  const clearYtPlayer = useAppStore((s) => s.clearYtPlayer);

  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const readyRef = useRef(false);
  const activeFallbackRef = useRef<string>("");
  const lastEndedVideoRef = useRef<string | null>(null);
  const [iframeSrc, setIframeSrc] = useState<string>("");
  const [minimized, setMinimized] = useState(false);

  const sendToPlayer = (msg: Record<string, unknown>) => {
    try {
      iframeRef.current?.contentWindow?.postMessage(msg, YT_EMBED_ORIGIN);
    } catch {
      // Ignore if iframe isn't ready yet
    }
  };

  const stopPlayback = () => {
    lastEndedVideoRef.current = null;
    activeFallbackRef.current = "";
    readyRef.current = false;
    sendToPlayer({ type: "stop" });
    setIframeSrc("");
    clearYtPlayer();
    api.reportYtNowPlaying(null).catch(() => {});
  };

  useEffect(() => {
    registerYtController({
      togglePlayPause: () => sendToPlayer({ type: "toggle" }),
      seekMs: (ms: number) => {
        const clamped = Math.max(0, ms);
        sendToPlayer({ type: "seek", seconds: clamped / 1000 });
        setYtPlayer({ positionMs: clamped });
      },
      stop: stopPlayback,
    });
    return () => registerYtController(null);
  }, []);

  // Listen to messages from our loopback YouTube embed proxy (`http://127.0.0.1:43822`)
  useEffect(() => {
    const onMessage = (ev: MessageEvent) => {
      if (ev.origin !== YT_EMBED_ORIGIN) return;
      const msg = ev.data;
      if (!msg || typeof msg !== "object") return;

      const cur = useAppStore.getState().ytPlayer;
      if (msg.type === "ready") {
        readyRef.current = true;
        return;
      }
      if (!cur.active) return;

      if (msg.type === "time") {
        setYtPlayer({
          positionMs: typeof msg.positionMs === "number" ? msg.positionMs : cur.positionMs,
          durationMs: typeof msg.durationMs === "number" ? msg.durationMs : cur.durationMs,
          playing: Boolean(msg.playing),
        });
      } else if (msg.type === "state") {
        if (msg.data === 1) {
          lastEndedVideoRef.current = null;
          setYtPlayer({ playing: true, embedError: null });
        } else if (msg.data === 2) {
          setYtPlayer({ playing: false });
        } else if (msg.data === 0) {
          setYtPlayer({ playing: false });
          if (lastEndedVideoRef.current !== cur.videoId) {
            lastEndedVideoRef.current = cur.videoId;
            const q = useAppStore.getState().queue;
            if (q.items.length > 1) {
              void useAppStore.getState().queueNext();
            }
          }
        }
      } else if (msg.type === "error") {
        const code = Number(msg.code);
        const label =
          code === 101 || code === 150
            ? "Owner disabled embeds — opened in background."
            : "Could not play inline — opened in background.";
        setYtPlayer({ playing: false, embedError: label });
        const fallback = activeFallbackRef.current;
        if (fallback.startsWith("https://")) {
          api.openMusicUrlBg(fallback).catch(() => {});
        }
      }
    };

    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [setYtPlayer]);

  // Subscribe to backend yt_play / yt_stop events
  useEffect(() => {
    let unPlay: (() => void) | undefined;
    let unStop: (() => void) | undefined;

    api
      .onYtPlay((payload) => {
        lastEndedVideoRef.current = null;
        activeFallbackRef.current = payload.fallback_url;
        setMinimized(false);
        setYtPlayer({
          active: true,
          videoId: payload.video_id,
          title: payload.title,
          fallbackUrl: payload.fallback_url,
          playing: true,
          positionMs: 0,
          durationMs: 0,
          embedError: null,
        });
        if (readyRef.current && iframeRef.current) {
          sendToPlayer({ type: "load", videoId: payload.video_id });
        } else {
          setIframeSrc(`${YT_EMBED_ORIGIN}/player?v=${encodeURIComponent(payload.video_id)}`);
        }
      })
      .then((u) => (unPlay = u))
      .catch(() => {});

    api
      .onYtStop(() => {
        stopPlayback();
      })
      .then((u) => (unStop = u))
      .catch(() => {});

    let unControl: (() => void) | undefined;
    api
      .onYtControl((payload) => {
        if (payload.action === "toggle") {
          sendToPlayer({ type: "toggle" });
        } else if (payload.action === "seek" && typeof payload.position_ms === "number") {
          const clamped = Math.max(0, payload.position_ms);
          sendToPlayer({ type: "seek", seconds: clamped / 1000 });
          setYtPlayer({ positionMs: clamped });
        }
      })
      .then((u) => (unControl = u))
      .catch(() => {});

    return () => {
      unPlay?.();
      unStop?.();
      unControl?.();
    };
  }, []);

  // Sync embedded YouTube metadata to backend so listening devices see the track & thumbnail.
  const ytPosSec = Math.floor(ytPlayer.positionMs / 1000);
  useEffect(() => {
    if (!ytPlayer.active) return;
    api
      .reportYtNowPlaying({
        title: ytPlayer.title || "YouTube Music",
        artist: null,
        source: "youtube_music",
        playing: ytPlayer.playing,
        position_ms: ytPlayer.positionMs,
        duration_ms: ytPlayer.durationMs,
        artwork_url: ytPlayer.videoId
          ? `https://i.ytimg.com/vi/${ytPlayer.videoId}/hqdefault.jpg`
          : null,
      })
      .catch(() => {});
  }, [ytPlayer.active, ytPlayer.videoId, ytPlayer.title, ytPlayer.playing, ytPosSec, ytPlayer.durationMs]);

  if (!ytPlayer.active && !iframeSrc) return null;

  return (
    <div
      className="fixed right-4 bottom-[104px] z-40 w-[262px] bg-[#0a0a0a] border border-[#262626]"
      aria-label="Embedded YouTube player"
    >
      {/* Header strip */}
      <div className="h-8 px-2.5 flex items-center justify-between gap-2 border-b border-[#262626] bg-[#050505]">
        <div className="flex items-center gap-1.5 min-w-0">
          <span className="w-1.5 h-1.5 bg-[#22e58b] shrink-0" />
          <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-[#22e58b] shrink-0">
            YT
          </span>
          <span className="text-[11px] text-white/80 truncate">{ytPlayer.title || "YouTube Music"}</span>
        </div>
        <div className="flex items-center gap-0.5 shrink-0">
          {ytPlayer.fallbackUrl && (
            <button
              type="button"
              onClick={() => api.openMusicUrlBg(ytPlayer.fallbackUrl).catch(() => {})}
              className="w-6 h-6 flex items-center justify-center text-white/50 hover:text-white"
              title="Open in YouTube Music"
            >
              <ExternalLink className="w-3 h-3" />
            </button>
          )}
          <button
            type="button"
            onClick={() => setMinimized((m) => !m)}
            className="w-6 h-6 flex items-center justify-center text-white/50 hover:text-white"
            title={minimized ? "Show video" : "Minimize video"}
          >
            {minimized ? <ChevronUp className="w-3.5 h-3.5" /> : <ChevronDown className="w-3.5 h-3.5" />}
          </button>
          <button
            type="button"
            onClick={stopPlayback}
            className="w-6 h-6 flex items-center justify-center text-white/50 hover:text-[#ff2d55]"
            title="Stop YouTube player"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Keep iframe mounted when minimized so audio continues playing */}
      <div
        className="overflow-hidden bg-black transition-[height] duration-150"
        style={{ height: minimized ? 0 : 146 }}
      >
        {iframeSrc && (
          <iframe
            ref={iframeRef}
            src={iframeSrc}
            title="YouTube Music Player"
            referrerPolicy="strict-origin-when-cross-origin"
            allow="autoplay; encrypted-media; picture-in-picture"
            className="w-[260px] h-[146px] border-0 block bg-black"
          />
        )}
      </div>

      {ytPlayer.embedError && (
        <div className="px-2.5 py-1.5 border-t border-[#262626] font-mono text-[10px] text-amber-300 leading-snug">
          {ytPlayer.embedError}
        </div>
      )}
    </div>
  );
};
