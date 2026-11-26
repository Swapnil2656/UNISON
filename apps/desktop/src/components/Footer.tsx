import React from "react";
import { useAppStore } from "../store/useAppStore";

export const Footer: React.FC = () => {
  const { status, appInfo } = useAppStore();
  const host = status?.host;
  const client = status?.client;

  const label = host
    ? host.transport && !host.transport.playing
      ? "HOST // PAUSED"
      : "HOST // STREAMING"
    : client
      ? client.connected
        ? client.ready
          ? "SPEAKER // IN SYNC"
          : "SPEAKER // MATCHING CLOCKS"
        : "SPEAKER // DISCONNECTED"
      : status?.mode === "starting"
        ? "STARTING…"
        : "READY";

  return (
    <footer className="fixed bottom-0 left-0 right-0 h-8 z-40 bg-ink text-paper border-t-2 border-ink px-4 flex items-center justify-between font-mono text-[11px]">
      <div className="flex items-center gap-4">
        <span className="font-bold text-acid">{label}</span>
        {host && (
          <>
            <span className="text-stone">|</span>
            <span>OUT: {host.output_device}</span>
            <span className="text-stone">|</span>
            <span>SENT: {host.audio.packets_sent.toLocaleString()} PKTS</span>
          </>
        )}
        {client && (
          <>
            <span className="text-stone">|</span>
            <span>OUT: {client.output_device}</span>
            <span className="text-stone">|</span>
            <span>BUFFER: {client.buffer_ms.toFixed(0)} MS</span>
          </>
        )}
      </div>
      <span className="uppercase">
        {appInfo ? `${appInfo.device_name} // ${appInfo.platform} // v${appInfo.version}` : ""}
      </span>
    </footer>
  );
};
