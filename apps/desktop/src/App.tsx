import React, { useEffect, useRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import * as api from "./lib/api";
import { useAppStore } from "./store/useAppStore";
import { Sidebar } from "./components/Sidebar";
import { NoticeBanner } from "./components/NoticeBanner";
import { ConfirmModal } from "./components/ConfirmModal";
import { IdleModeSelector } from "./components/IdleModeSelector";
import { HostCommandCenter } from "./components/HostCommandCenter";
import { ClientReceiverStation } from "./components/ClientReceiverStation";
import { PrecisionAudioMatrix } from "./components/PrecisionAudioMatrix";
import { QueueView } from "./components/QueueView";
import { TelemetryView } from "./components/TelemetryView";

const LiquidBackdrop: React.FC = () => {
  const { status, hostTelemetry } = useAppStore();
  const mode = status?.mode ?? "idle";
  const client = status?.client;
  const host = status?.host;

  const rms = hostTelemetry?.rms_db ?? -120;
  const energy = mode === "host" ? Math.max(0, Math.min(1, (rms + 55) / 50)) : 0;

  // Deep dark obsidian canvas with subtle ambient pools for Liquid Glass refraction
  const orb1 =
    mode === "host"
      ? `rgba(104, 128, 255, ${(0.18 + energy * 0.18).toFixed(3)})`
      : mode === "client"
        ? !client?.connected
          ? "rgba(255, 76, 110, 0.18)"
          : client.ready
            ? "rgba(38, 210, 152, 0.17)"
            : "rgba(255, 186, 58, 0.15)"
        : "rgba(110, 120, 155, 0.14)";

  const orb2 =
    mode === "host"
      ? `rgba(56, 198, 240, ${(0.12 + energy * 0.14).toFixed(3)})`
      : mode === "client"
        ? !client?.connected
          ? "rgba(160, 58, 120, 0.12)"
          : client.ready
            ? "rgba(64, 150, 210, 0.13)"
            : "rgba(110, 100, 180, 0.12)"
        : "rgba(90, 105, 130, 0.10)";

  const orb3 =
    mode === "host"
      ? `rgba(140, 88, 220, ${(0.12 + energy * 0.12).toFixed(3)})`
      : mode === "client" && client?.ready
        ? "rgba(90, 110, 190, 0.10)"
        : "rgba(120, 110, 150, 0.08)";

  const pulseScale = mode === "host" && host?.transport?.playing !== false ? 1 + energy * 0.12 : 1;

  return (
    <div
      className="pointer-events-none fixed inset-0 overflow-hidden z-0"
      aria-hidden="true"
      style={{
        background:
          "linear-gradient(155deg, #07070a 0%, #050507 52%, #08080c 100%)",
      }}
    >
      {/* Top-left subtle refraction pool */}
      <div
        className="absolute -top-36 -left-24 w-[620px] h-[580px] rounded-full blur-[130px] transition-all duration-700 animate-liquid-1"
        style={{
          background: `radial-gradient(circle, ${orb1} 0%, transparent 68%)`,
          transform: `scale(${pulseScale})`,
        }}
      />
      {/* Bottom-right subtle refraction pool */}
      <div
        className="absolute -bottom-44 -right-28 w-[640px] h-[600px] rounded-full blur-[140px] transition-all duration-700 animate-liquid-2"
        style={{
          background: `radial-gradient(circle, ${orb2} 0%, transparent 68%)`,
        }}
      />
      {/* Center-right subtle prismatic pool */}
      <div
        className="absolute top-[24%] left-[40%] w-[500px] h-[460px] rounded-full blur-[145px] transition-all duration-700 animate-liquid-3"
        style={{
          background: `radial-gradient(circle, ${orb3} 0%, transparent 68%)`,
        }}
      />
      {/* Subtle dark studio top sheen */}
      <div
        className="absolute inset-0 opacity-25"
        style={{
          background:
            "radial-gradient(ellipse 75% 42% at 50% -12%, rgba(255,255,255,0.08), transparent 65%)",
        }}
      />
    </div>
  );
};

export const App: React.FC = () => {
  const { status, view } = useAppStore();
  const mode = status?.mode ?? "idle";
  const allowCloseRef = useRef(false);

  useEffect(() => {
    const store = useAppStore.getState();
    store.init();

    // Intercept native macOS red close button when a session is active
    let unlistenClose: (() => void) | undefined;
    try {
      const win = getCurrentWindow();
      win
        .onCloseRequested(async (event) => {
          if (allowCloseRef.current) return;
          const state = useAppStore.getState();
          const m = state.status?.mode ?? "idle";
          if (m === "host" || m === "client") {
            event.preventDefault();
            state.ask({
              title: m === "host" ? "Stop hosting and quit?" : "Leave session and quit?",
              message:
                m === "host"
                  ? "All connected speakers will stop playing this session."
                  : "This computer will stop playing the session.",
              confirmLabel: m === "host" ? "Stop & Quit" : "Leave & Quit",
              destructive: true,
              onConfirm: async () => {
                allowCloseRef.current = true;
                await state.stop();
                await api.closeWindow();
              },
            });
          }
        })
        .then((u) => (unlistenClose = u))
        .catch(() => {});
    } catch {
      // Ignore outside Tauri runtime
    }

    // Supported audio files dropped anywhere on the window
    let unlistenDrop: (() => void) | undefined;
    api
      .onFileDrop((paths) => {
        const audio = paths.find((p) => /\.(wave?|mp3|flac|ogg|m4a|aac)$/i.test(p));
        const state = useAppStore.getState();
        if (!audio) {
          state.setNotice({
            kind: "error",
            text: "Please drop a supported audio file (WAV, MP3, FLAC, OGG, M4A, or AAC).",
          });
          return;
        }
        if (state.status?.mode === "idle") {
          state.useFile(audio);
        } else if (state.status?.mode === "host" || state.status?.mode === "client") {
          state.addToQueue(audio);
        }
      })
      .then((u) => (unlistenDrop = u))
      .catch(() => {});

    const onKey = (e: KeyboardEvent) => {
      const typing =
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLSelectElement ||
        e.target instanceof HTMLTextAreaElement;
      const state = useAppStore.getState();

      if (e.code === "Space" && !typing && state.status?.host?.transport) {
        e.preventDefault();
        state.togglePlay();
      }
      if (e.key === "Escape") {
        if (state.confirm) state.closeConfirm();
        else if (state.view !== "engine") state.setView("engine");
      }
      if (e.metaKey || e.ctrlKey) {
        if (e.key === "1") {
          e.preventDefault();
          state.setView("engine");
        } else if (e.key === "2" && state.status?.mode === "host") {
          e.preventDefault();
          state.setView("matrix");
        } else if (e.key === "3" && (state.status?.mode === "host" || state.status?.mode === "client")) {
          e.preventDefault();
          state.setView("queue");
        } else if (e.key === "4" && (state.status?.mode === "host" || state.status?.mode === "client")) {
          e.preventDefault();
          state.setView("telemetry");
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      unlistenClose?.();
      unlistenDrop?.();
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const screen = () => {
    if (view === "matrix") return <PrecisionAudioMatrix />;
    if (view === "queue") return <div className="px-6 py-4"><QueueView /></div>;
    if (view === "telemetry") return <TelemetryView />;
    if (mode === "host") return <HostCommandCenter />;
    if (mode === "client") return <ClientReceiverStation />;
    return <IdleModeSelector />;
  };

  return (
    <div className="relative h-full w-full overflow-hidden text-white/95">
      <LiquidBackdrop />

      {/* Top drag band spanning window */}
      <div data-tauri-drag-region className="fixed top-0 left-0 right-0 h-5 z-20" />

      {/* Full-height scrollable content layer */}
      <main className="fixed inset-0 left-[248px] z-10 overflow-y-auto pt-4 pb-5">
        <NoticeBanner />
        <div key={`${view}-${mode}`} className="animate-view-in min-h-full">
          {screen()}
        </div>
      </main>

      <Sidebar />
      <ConfirmModal />
    </div>
  );
};

export default App;
