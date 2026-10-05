import React from "react";
import { useAppStore } from "../store/useAppStore";
import { MarqueeBanner } from "./MarqueeBanner";
import * as api from "../lib/tauri";
import { User, Minus, Square, X } from "lucide-react";

export const Header: React.FC = () => {
  const { mode, view, setView, showConfirm, stopHosting, disconnectClient } = useAppStore();

  const handleClose = () => {
    if (mode === "host") {
      showConfirm({
        title: "TERMINATE BROADCAST SESSION?",
        message: "You are actively hosting an audio stream. Closing the window will disconnect all connected speakers.",
        confirmLabel: "TERMINATE & CLOSE",
        onConfirm: async () => {
          await stopHosting();
          await api.closeWindow();
        },
      });
    } else if (mode === "client") {
      showConfirm({
        title: "DISCONNECT FROM SPEAKER HOST?",
        message: "You are actively receiving audio. Closing the window will disconnect from the host.",
        confirmLabel: "DISCONNECT & CLOSE",
        onConfirm: async () => {
          await disconnectClient();
          await api.closeWindow();
        },
      });
    } else {
      api.closeWindow();
    }
  };

  return (
    <header className="fixed top-0 left-0 right-0 z-50 flex flex-col border-b-2 border-[#1a1c19]">
      {/* Draggable Title Bar */}
      <div
        className="h-12 bg-[#1a1c19] text-[#fafaf5] flex items-center justify-between px-4 cursor-grab active:cursor-grabbing select-none"
        data-tauri-drag-region=""
      >
        {/* Left Branding */}
        <div className="flex items-center gap-4">
          <div className="flex items-center gap-2">
            <span className="font-headline-sm text-lg uppercase tracking-wider text-[#fafaf5]">
              SYNCSPEAKER
            </span>
            <span className="font-label-sm text-xs bg-[#e3e3de] text-[#1a1c19] px-1.5 py-0.5 border border-[#fafaf5] font-bold uppercase">
              REV 0.1
            </span>
          </div>

          <div className="hidden md:flex items-center gap-2 px-2 py-1 bg-[#eeeee9]/10 border border-[#777962]/40">
            <span className="w-2 h-2 bg-[#e8ff4a] inline-block animate-neo-pulse"></span>
            <span className="font-label-sm text-xs text-[#e8ff4a] tracking-wider">
              {mode === "host"
                ? "HOSTING ACTIVE // BROADCAST 48K"
                : mode === "client"
                ? "CLIENT LOCKED // SUB-MS SYNC"
                : "ENGINE READY // PROTOCOL v1"}
            </span>
          </div>
        </div>

        {/* Center / Right Nav and Window Controls */}
        <div className="flex items-center gap-4">
          {/* Mode Switcher Tabs */}
          <nav className="flex items-center bg-[#eeeee9]/20 p-0.5 border border-[#777962]/50">
            <button
              type="button"
              onClick={() => setView("idle")}
              className={`px-3 py-1 font-label-md text-xs uppercase tracking-wider transition-colors font-bold ${
                view === "idle"
                  ? "bg-[#e8ff4a] text-[#191e00] border border-[#1a1c19]"
                  : "text-[#fafaf5] hover:text-[#e8ff4a]"
              }`}
            >
              IDLE
            </button>
            <span className="text-[#777962] text-xs px-1">|</span>
            <button
              type="button"
              onClick={() => setView("host")}
              className={`px-3 py-1 font-label-md text-xs uppercase tracking-wider transition-colors font-bold ${
                view === "host"
                  ? "bg-[#e8ff4a] text-[#191e00] border border-[#1a1c19]"
                  : "text-[#fafaf5] hover:text-[#e8ff4a]"
              }`}
            >
              HOST
            </button>
            <span className="text-[#777962] text-xs px-1">|</span>
            <button
              type="button"
              onClick={() => setView("client")}
              className={`px-3 py-1 font-label-md text-xs uppercase tracking-wider transition-colors font-bold ${
                view === "client"
                  ? "bg-[#e8ff4a] text-[#191e00] border border-[#1a1c19]"
                  : "text-[#fafaf5] hover:text-[#e8ff4a]"
              }`}
            >
              CLIENT
            </button>
          </nav>

          {/* User Icon & Window Controls */}
          <div className="flex items-center border-l border-[#777962]/40 pl-4 gap-2">
            <div className="w-8 h-8 rounded-full bg-[#596400] flex items-center justify-center">
              <User className="text-[#ffffff] w-4 h-4" />
            </div>

            <div className="flex items-center">
              <button
                aria-label="Minimize window"
                onClick={() => api.minimizeWindow()}
                className="w-7 h-7 flex items-center justify-center border border-[#777962]/40 bg-[#eeeee9]/10 hover:bg-[#eeeee9]/30 text-[#fafaf5] transition-colors"
                type="button"
              >
                <Minus className="w-3.5 h-3.5" />
              </button>
              <button
                aria-label="Maximize window"
                onClick={() => api.toggleMaximizeWindow()}
                className="w-7 h-7 flex items-center justify-center border-t border-b border-r border-[#777962]/40 bg-[#eeeee9]/10 hover:bg-[#eeeee9]/30 text-[#fafaf5] transition-colors"
                type="button"
              >
                <Square className="w-3 h-3" />
              </button>
              <button
                aria-label="Close window"
                onClick={handleClose}
                className="w-7 h-7 flex items-center justify-center border-t border-b border-r border-[#777962]/40 bg-[#eeeee9]/10 hover:bg-[#ba1a1a] hover:text-[#ffffff] text-[#fafaf5] transition-colors"
                type="button"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Marquee Banner */}
      <MarqueeBanner />
    </header>
  );
};
