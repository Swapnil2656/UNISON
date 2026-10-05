import React, { useEffect } from "react";
import { useAppStore } from "./store/useAppStore";
import { Header } from "./components/Header";
import { Sidebar } from "./components/Sidebar";
import { Footer } from "./components/Footer";
import { ErrorBanner } from "./components/ErrorBanner";
import { ConfirmModal } from "./components/ConfirmModal";
import { IdleModeSelector } from "./components/IdleModeSelector";
import { HostCommandCenter } from "./components/HostCommandCenter";
import { ClientReceiverStation } from "./components/ClientReceiverStation";
import { PrecisionAudioMatrix } from "./components/PrecisionAudioMatrix";
import { onDragDropFile, getAudioFileInfo } from "./lib/tauri";

export const App: React.FC = () => {
  const { mode, view, init, togglePlay, setView, setError } = useAppStore();

  useEffect(() => {
    // Initialize backend data and events
    init();

    // Listen for OS native file drag and drops (Tauri Webview)
    let unlistenDragDrop: (() => void) | undefined;
    onDragDropFile(async (filePath) => {
      if (filePath.toLowerCase().endsWith(".wav")) {
        try {
          const info = await getAudioFileInfo(filePath);
          useAppStore.setState({ selectedFile: info, audioFile: info });
        } catch (err) {
          setError(`File error: ${err}`);
        }
      } else {
        setError("Only uncompressed .wav audio files are supported.");
      }
    }).then((unlisten) => {
      unlistenDragDrop = unlisten;
    });

    // Global keyboard shortcuts
    const handleKeyDown = (e: KeyboardEvent) => {
      // Spacebar for play/pause if not typing in an input
      if (
        e.code === "Space" &&
        !(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement)
      ) {
        if (useAppStore.getState().mode === "host") {
          e.preventDefault();
          togglePlay();
        }
      }

      // Escape to close modals or return to audio engine
      if (e.key === "Escape") {
        if (useAppStore.getState().confirmDialog) {
          useAppStore.getState().hideConfirm();
        } else if (useAppStore.getState().view === "matrix") {
          const m = useAppStore.getState().mode;
          setView(m === "idle" ? "idle" : m);
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown);

    return () => {
      if (unlistenDragDrop) unlistenDragDrop();
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [init, togglePlay, setView, setError]);

  // Determine active view component
  const renderActiveScreen = () => {
    if (view === "matrix") {
      return <PrecisionAudioMatrix />;
    }

    if (view === "host" || (mode === "host" && view === "idle")) {
      return <HostCommandCenter />;
    }

    if (view === "client" || (mode === "client" && view === "idle")) {
      return <ClientReceiverStation />;
    }

    return <IdleModeSelector />;
  };

  return (
    <div className="bg-[#fafaf5] text-[#1a1c19] min-h-screen flex flex-col font-sans select-none antialiased">
      {/* Neo-Brutalist Frameless Titlebar & Marquee */}
      <Header />

      {/* Hardware Rack Left Sidebar */}
      <Sidebar />

      {/* Main Workspace Area (Offset by sidebar width and header height) */}
      <div className="pl-64">
        <main className="relative pt-20 pb-8 min-h-screen bg-[#fafaf5] flex flex-col">
          {/* Sticky Error Notice Banner */}
          <ErrorBanner />

          {/* Active Screen View */}
          <div className="flex-1 w-full flex flex-col">
            {renderActiveScreen()}
          </div>
        </main>
      </div>

      {/* Fixed Status Footer */}
      <Footer />

      {/* In-Page Confirmation Dialog */}
      <ConfirmModal />
    </div>
  );
};

export default App;
