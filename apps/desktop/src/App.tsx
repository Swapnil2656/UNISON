import React, { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import * as api from "./lib/api";
import { useAppStore } from "./store/useAppStore";
import { Sidebar } from "./components/Sidebar";
import { ConfirmModal } from "./components/ConfirmModal";
import { IdleModeSelector } from "./components/IdleModeSelector";
import { HostCommandCenter } from "./components/HostCommandCenter";
import { ClientReceiverStation } from "./components/ClientReceiverStation";
import { SoundStudioView } from "./components/SoundStudioView";
import { QueueView } from "./components/QueueView";
import { CommunityView } from "./components/CommunityView";
import { TelemetryView } from "./components/TelemetryView";
import { OnboardingModal } from "./components/OnboardingModal";
import { PlayerBar } from "./components/PlayerBar";
import { YouTubePlayerHost } from "./components/YouTubePlayerHost";
import { HeroGraffiti } from "./components/HeroGraffiti";
import { AmbientBottomGlow } from "./components/AmbientBottomGlow";

export const App: React.FC = () => {
  const { status, view, showOnboarding, setShowOnboarding, init } = useAppStore();
  const mode = status?.mode ?? "idle";
  const allowCloseRef = useRef(false);
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const sidebarPinnedRef = useRef(false);
  const closeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const openSidebar = () => {
    if (closeTimerRef.current) {
      clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
    setSidebarOpen(true);
  };

  const scheduleCloseSidebar = () => {
    if (sidebarPinnedRef.current) return;
    if (closeTimerRef.current) clearTimeout(closeTimerRef.current);
    closeTimerRef.current = setTimeout(() => {
      if (!sidebarPinnedRef.current) setSidebarOpen(false);
      closeTimerRef.current = null;
    }, 160);
  };

  useEffect(() => {
    return () => {
      if (closeTimerRef.current) clearTimeout(closeTimerRef.current);
    };
  }, []);

  const contentLeft = sidebarOpen ? 220 : 64;

  // Re-hydrate store on mount AND automatically after Vite HMR replaces the store module.
  useEffect(() => {
    init();
  }, [init]);

  useEffect(() => {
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
        if (state.view === "queue" || state.status?.mode === "host" || state.status?.mode === "client") {
          state.addToQueue(audio);
        } else {
          state.useFile(audio);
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
        } else if (e.key === "2") {
          e.preventDefault();
          state.setView("matrix");
        } else if (e.key === "3") {
          e.preventDefault();
          state.setView("queue");
        } else if (e.key === "4") {
          e.preventDefault();
          state.setView("community");
        } else if (e.key === "5") {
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
    if (view === "dj") return <SoundStudioView initialTab="dj" />;
    if (view === "matrix") return <SoundStudioView initialTab="speakers" />;
    if (view === "queue") return <QueueView />;
    if (view === "community") return <CommunityView />;
    if (view === "telemetry") return <TelemetryView />;
    if (mode === "host") return <HostCommandCenter />;
    if (mode === "client") return <ClientReceiverStation />;
    return <IdleModeSelector />;
  };

  return (
    <div className="edgy-ui relative h-full w-full overflow-hidden bg-[#000000] text-white">
      {/* Top drag band */}
      <div data-tauri-drag-region className="fixed top-0 left-0 right-0 h-7 z-20" />

      {/* Wireframe: collapsible icon-rail sidebar (64px icons -> 220px full labels on hover, pushes content right) */}
      <Sidebar
        open={sidebarOpen}
        onMouseEnter={openSidebar}
        onMouseLeave={scheduleCloseSidebar}
        onPinChange={(pinned) => {
          sidebarPinnedRef.current = pinned;
          if (pinned) openSidebar();
          else scheduleCloseSidebar();
        }}
      />

      {/* Universal bottom-to-1/4-screen ambient glow synced to music & track banner color */}
      <AmbientBottomGlow />

      {/* Universal top ribbon visualizer: anchored full-window width so hovering the sidebar never resizes or fluctuates it */}
      <div
        aria-hidden="true"
        className={`pointer-events-none fixed top-0 left-0 right-0 z-[5] overflow-hidden ${
          view === "engine" && mode === "idle" ? "h-[232px]" : "h-[300px]"
        }`}
        style={
          view !== "engine" || mode !== "idle"
            ? {
                WebkitMaskImage: "linear-gradient(to bottom, #000 0%, #000 72%, transparent 100%)",
                maskImage: "linear-gradient(to bottom, #000 0%, #000 72%, transparent 100%)",
                opacity: 0.4,
              }
            : undefined
        }
      >
        <HeroGraffiti />
      </div>

      {/* Wireframe: right workspace shifts to make space for the sidebar, fills full width when hidden */}
      <main
        className={`fixed top-0 right-0 bottom-[96px] z-10 bg-transparent flex flex-col transition-[left] duration-200 ease-out ${
          view === "engine" && mode === "idle" ? "overflow-hidden" : "overflow-y-auto"
        }`}
        style={{ left: contentLeft }}
      >
        <div
          key={`${view === "dj" || view === "matrix" ? "sound" : view}-${mode}`}
          className="animate-view-in flex-1 min-h-0 flex flex-col"
        >
          {screen()}
        </div>
      </main>

      {/* Wireframe: bottom horizontal bar shifts in sync with sidebar */}
      <PlayerBar leftOffset={contentLeft} />

      {/* Embedded YouTube Music mini-player (persists across all screens) */}
      <YouTubePlayerHost />

      <ConfirmModal />
      {showOnboarding && <OnboardingModal onClose={() => setShowOnboarding(false)} />}
    </div>
  );
};

export default App;
