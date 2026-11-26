import React from "react";
import { Minus, Square, X } from "lucide-react";
import * as api from "../lib/api";
import { spacedCode, useAppStore } from "../store/useAppStore";
import { MarqueeBanner } from "./MarqueeBanner";

export const Header: React.FC = () => {
  const { status, appInfo, ask, stop } = useAppStore();
  const mode = status?.mode ?? "idle";

  const close = () => {
    if (mode === "host" || mode === "client") {
      ask({
        title: mode === "host" ? "Stop hosting and close?" : "Leave the session and close?",
        message:
          mode === "host"
            ? "Every computer playing this session will stop."
            : "This computer will stop playing the session.",
        confirmLabel: "Close SyncSpeaker",
        destructive: true,
        onConfirm: async () => {
          await stop();
          await api.closeWindow();
        },
      });
    } else {
      api.closeWindow();
    }
  };

  const modeLabel =
    mode === "host"
      ? `HOSTING // CODE ${spacedCode(status!.host!.code)}`
      : mode === "client"
        ? `SPEAKER // ${status!.client!.host_name.toUpperCase()}`
        : mode === "starting"
          ? "STARTING…"
          : "READY";

  return (
    <header className="fixed top-0 left-0 right-0 z-40 bg-ink text-paper">
      <div className="h-10 flex items-center justify-between px-4 border-b-2 border-ink" data-tauri-drag-region>
        <div className="flex items-center gap-3 pointer-events-none">
          <span className="font-display text-base tracking-tight text-acid">SYNCSPEAKER</span>
          <span className="font-mono text-[10px] border border-paper/40 px-1.5 py-0.5">
            v{appInfo?.version ?? "—"}
          </span>
          <span className="w-1.5 h-1.5 bg-acid inline-block animate-neo-pulse" />
          <span className="font-mono text-[11px] tracking-wider">{modeLabel}</span>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-label="Minimize"
            onClick={() => api.minimizeWindow()}
            className="w-8 h-7 flex items-center justify-center hover:bg-paper/15"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            aria-label="Maximize"
            onClick={() => api.toggleMaximizeWindow()}
            className="w-8 h-7 flex items-center justify-center hover:bg-paper/15"
          >
            <Square className="w-3 h-3" />
          </button>
          <button
            type="button"
            aria-label="Close"
            onClick={close}
            className="w-8 h-7 flex items-center justify-center hover:bg-alert"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>
      <MarqueeBanner />
    </header>
  );
};
