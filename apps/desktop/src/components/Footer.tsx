import React from "react";
import { useAppStore } from "../store/useAppStore";

export const Footer: React.FC = () => {
  const { mode, isPlaying } = useAppStore();

  const statusLabel = mode === "host"
    ? (isPlaying ? "STREAMING // ACTIVE" : "HOST // PAUSED")
    : mode === "client"
    ? "RECEIVER // SYNCHRONIZED"
    : "STATUS: ARMED";

  return (
    <footer className="fixed bottom-0 left-0 right-0 h-8 bg-[#2f312e] text-[#fafaf5] border-t-2 border-[#1a1c19] z-50 flex items-center justify-between px-4 font-label-sm text-xs select-none">
      <div className="flex items-center gap-4">
        <span className="font-bold">{statusLabel}</span>
        <span className="text-[#777962]">|</span>
        <span className="font-mono">BUFFER: 64 SAMPLES (1.33ms)</span>
        <span className="text-[#777962]">|</span>
        <span className="font-mono">CHANNELS: 2 IN / 8 OUT</span>
      </div>
      <div className="flex items-center gap-2">
        <span className="w-1.5 h-1.5 bg-[#75fca7] inline-block animate-neo-pulse"></span>
        <span className="font-mono uppercase text-xs">TAURI CORE v2 ACTIVE</span>
      </div>
    </footer>
  );
};
