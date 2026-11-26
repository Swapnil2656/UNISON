import React from "react";
import { formatUptime, useAppStore } from "../store/useAppStore";

const Cell: React.FC<{ children: React.ReactNode; right?: boolean }> = ({ children, right }) => (
  <td className={`px-3 py-2 border-b border-ink/20 font-mono text-xs ${right ? "text-right" : ""}`}>{children}</td>
);

/** The network and sync numbers in one place */
export const TelemetryView: React.FC = () => {
  const { status, clients, hostTelemetry, clientTelemetry } = useAppStore();
  const host = status?.host;
  const client = status?.client;

  return (
    <div className="flex flex-col">
      <div className="bg-ink text-paper px-6 py-5 border-b-2 border-ink">
        <span className="font-mono text-xs text-acid font-bold">NET TELEMETRY</span>
        <h1 className="font-display text-3xl uppercase tracking-tighter leading-none m-0 mt-1">How the session is doing</h1>
      </div>
      <div className="p-6 flex flex-col gap-4">
        {host && (
          <>
            <div className="grid grid-cols-2 xl:grid-cols-4 gap-3 font-mono text-xs">
              <Stat label="PACKETS SENT" value={(hostTelemetry?.packets_sent ?? 0).toLocaleString()} />
              <Stat label="SPEAKERS" value={String(clients.length)} />
              <Stat label="UPTIME" value={formatUptime(host.uptime_secs)} />
              <Stat label="PEAK" value={`${(hostTelemetry?.peak_db ?? -120) <= -59.5 ? "-∞" : hostTelemetry!.peak_db.toFixed(1)} dBFS`} />
            </div>
            <div className="bg-white border-2 border-ink neo-shadow overflow-x-auto">
              <table className="w-full border-collapse">
                <thead className="bg-mist">
                  <tr className="font-mono text-[11px] text-left">
                    {["SPEAKER", "ADDRESS", "STATE", "ROUND TRIP", "BUFFERED", "SOUND CARD", "RECEIVED", "LATE"].map((h, i) => (
                      <th key={h} className={`px-3 py-2 border-b-2 border-ink ${i >= 3 ? "text-right" : ""}`}>
                        {h}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {clients.length === 0 && (
                    <tr>
                      <td colSpan={8} className="px-3 py-6 text-center font-body text-sm text-moss">
                        No speakers have joined yet.
                      </td>
                    </tr>
                  )}
                  {clients.map((c) => (
                    <tr key={c.id}>
                      <Cell>{c.name}</Cell>
                      <Cell>
                        <span className="selectable">{c.addr}</span>
                      </Cell>
                      <Cell>{c.synced ? "IN SYNC" : "SYNCING"}</Cell>
                      <Cell right>{c.rtt_ms.toFixed(1)} ms</Cell>
                      <Cell right>{c.buffer_ms.toFixed(0)} ms</Cell>
                      <Cell right>{c.output_latency_ms === null ? "—" : `${c.output_latency_ms.toFixed(1)} ms`}</Cell>
                      <Cell right>{c.packets_received.toLocaleString()}</Cell>
                      <Cell right>{c.packets_dropped.toLocaleString()}</Cell>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
        {client && (
          <div className="grid grid-cols-2 xl:grid-cols-4 gap-3 font-mono text-xs">
            <Stat label="STATE" value={(clientTelemetry?.state ?? client.sync_state).toUpperCase()} />
            <Stat label="CLOCK DIFFERENCE" value={`${client.offset_ms.toFixed(2)} ms`} />
            <Stat label="ROUND TRIP" value={`${client.rtt_ms.toFixed(2)} ms`} />
            <Stat label="DRIFT" value={`${client.drift_ms_per_sec.toFixed(3)} ms/s`} />
            <Stat label="BUFFERED" value={`${client.buffer_ms.toFixed(0)} ms`} />
            <Stat label="SOUND CARD" value={client.output_latency_ms === null ? "—" : `${client.output_latency_ms.toFixed(1)} ms`} />
            <Stat label="RECEIVED" value={client.packets_received.toLocaleString()} />
            <Stat label="LATE, SKIPPED" value={client.late_drops.toLocaleString()} />
          </div>
        )}
        {!host && !client && (
          <div className="border-2 border-dashed border-ink p-8 font-body text-sm text-moss text-center">
            Telemetry appears while hosting or playing a session.
          </div>
        )}
      </div>
    </div>
  );
};

const Stat: React.FC<{ label: string; value: string }> = ({ label, value }) => (
  <div className="bg-white border-2 border-ink p-3 neo-shadow-sm flex flex-col gap-1">
    <span className="text-[11px] text-moss font-bold">{label}</span>
    <span className="font-display text-xl selectable">{value}</span>
  </div>
);
