import React from "react";
import { useAppStore } from "../store/useAppStore";

export const Footer: React.FC = () => {
  const { status, appInfo } = useAppStore();
  const host = status?.host;
  const client = status?.client;

  const stateText = host
    ? host.transport && !host.transport.playing
      ? "Paused"
      : "Streaming 48 kHz PCM"
    : client
      ? client.connected
        ? client.ready
          ? "Synchronized"
          : "Matching clocks"
        : "Disconnected"
      : status?.mode === "starting"
        ? "Starting engine…"
        : "Ready";

  const dotColor = host
    ? host.transport && !host.transport.playing
      ? "bg-amber-300"
      : "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]"
    : client
      ? client.connected
        ? client.ready
          ? "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]"
          : "bg-amber-300"
        : "bg-rose-400"
      : "bg-white/40";

  return (
    <footer className="lg-chrome fixed bottom-3 left-[256px] right-4 h-[34px] z-30 rounded-full px-4 flex items-center justify-between text-[11px] text-white/58 tabular">
      <div className="flex items-center gap-3 min-w-0 truncate">
        <span className="inline-flex items-center gap-1.5 text-white/85 font-medium shrink-0">
          <span className={`w-1.5 h-1.5 rounded-full ${dotColor}`} />
          {stateText}
        </span>
        {host && (
          <>
            <span className="text-white/20">•</span>
            <span className="truncate">{host.output_device}</span>
            <span className="text-white/20">•</span>
            <span className="font-mono text-[10.5px] shrink-0">
              {host.audio.packets_sent.toLocaleString()} pkts
            </span>
          </>
        )}
        {client && (
          <>
            <span className="text-white/20">•</span>
            <span className="truncate">{client.output_device}</span>
            <span className="text-white/20">•</span>
            <span className="font-mono text-[10.5px] shrink-0">
              {client.buffer_ms.toFixed(0)} ms buffered
            </span>
          </>
        )}
      </div>

      <span className="shrink-0 text-white/45">
        {appInfo ? `${appInfo.device_name} · Protocol v${appInfo.protocol_version}` : ""}
      </span>
    </footer>
  );
};
