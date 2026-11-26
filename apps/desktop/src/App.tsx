import React, { useEffect } from "react";
import * as api from "./lib/api";
import { useAppStore } from "./store/useAppStore";
import { Header } from "./components/Header";
import { Sidebar } from "./components/Sidebar";
import { Footer } from "./components/Footer";
import { NoticeBanner } from "./components/NoticeBanner";
import { ConfirmModal } from "./components/ConfirmModal";
import { IdleModeSelector } from "./components/IdleModeSelector";
import { HostCommandCenter } from "./components/HostCommandCenter";
import { ClientReceiverStation } from "./components/ClientReceiverStation";
import { PrecisionAudioMatrix } from "./components/PrecisionAudioMatrix";
import { TelemetryView } from "./components/TelemetryView";

export const App: React.FC = () => {
  const { status, view } = useAppStore();
  const mode = status?.mode ?? "idle";

  useEffect(() => {
    const store = useAppStore.getState();
    store.init();

    // WAV files dropped anywhere on the window
    let unlisten: (() => void) | undefined;
    api
      .onFileDrop((paths) => {
        const wav = paths.find((p) => /\.wave?$/i.test(p));
        const state = useAppStore.getState();
        if (state.status?.mode !== "idle") return;
        if (wav) state.useFile(wav);
        else state.setNotice({ kind: "error", text: "SyncSpeaker plays WAV files. Drop a .wav file." });
      })
      .then((u) => (unlisten = u))
      .catch(() => {});

    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement || e.target instanceof HTMLTextAreaElement;
      const state = useAppStore.getState();
      if (e.code === "Space" && !typing && state.status?.host?.transport) {
        e.preventDefault();
        state.togglePlay();
      }
      if (e.key === "Escape") {
        if (state.confirm) state.closeConfirm();
        else if (state.view !== "engine") state.setView("engine");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      unlisten?.();
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const screen = () => {
    if (view === "matrix") return <PrecisionAudioMatrix />;
    if (view === "telemetry") return <TelemetryView />;
    if (mode === "host") return <HostCommandCenter />;
    if (mode === "client") return <ClientReceiverStation />;
    return <IdleModeSelector />;
  };

  return (
    <div className="h-full bg-paper text-ink">
      <Header />
      <Sidebar />
      <main className="fixed top-[68px] bottom-8 left-64 right-0 overflow-y-auto bg-paper">
        <NoticeBanner />
        {screen()}
      </main>
      <Footer />
      <ConfirmModal />
    </div>
  );
};

export default App;
