import React from "react";
import { AlertTriangle, CheckCircle2, Info } from "lucide-react";
import type { ClientSpeakerInfo } from "../lib/api";
import { formatUptime, useAppStore } from "../store/useAppStore";

function diagnoseSpeaker(c: ClientSpeakerInfo): {
  grade: "Excellent" | "Good" | "Fair" | "Needs Attention";
  tone: "emerald" | "amber" | "rose";
  tips: string[];
} {
  const tips: string[] = [];
  let score = 100;
  if (!c.synced) {
    score -= 35;
    tips.push("Still locking clocks — keep the speaker connected for a few seconds.");
  }
  if (c.rtt_ms > 40) {
    score -= 30;
    tips.push(`High round-trip latency (${c.rtt_ms.toFixed(0)} ms). Move closer to the router or switch to 5 GHz Wi-Fi / Ethernet.`);
  } else if (c.rtt_ms > 18) {
    score -= 10;
    tips.push(`Moderate RTT (${c.rtt_ms.toFixed(0)} ms) — stable, though 5 GHz Wi-Fi can tighten sync further.`);
  }
  if (c.packets_dropped > 50) {
    score -= 35;
    tips.push(`${c.packets_dropped.toLocaleString()} late/dropped packets. Reduce Wi-Fi congestion or lower concurrent streams.`);
  } else if (c.packets_dropped > 0) {
    score -= 12;
    tips.push(`${c.packets_dropped} occasional late packet(s) skipped; normal on busy Wi-Fi.`);
  }
  if (c.output_latency_ms === null) {
    tips.push("Sound card didn't report its latency. Use Acoustic Align (mic) or manual delay trim in Speaker Matrix.");
  } else if (c.output_latency_ms > 80) {
    tips.push(`High output latency (${c.output_latency_ms.toFixed(0)} ms) — likely Bluetooth or TV processing. Auto-Align can compensate.`);
  }
  if (tips.length === 0) {
    tips.push("Locked and streaming cleanly with low jitter and zero drops.");
  }
  if (score >= 85) return { grade: "Excellent", tone: "emerald", tips };
  if (score >= 65) return { grade: "Good", tone: "emerald", tips };
  if (score >= 40) return { grade: "Fair", tone: "amber", tips };
  return { grade: "Needs Attention", tone: "rose", tips };
}

const StatCard: React.FC<{ label: string; value: string; tone?: "default" | "emerald" | "amber" }> = ({
  label,
  value,
  tone = "default",
}) => (
  <div className="lg-card rounded-[22px] p-4 flex flex-col gap-1">
    <span className="text-[11px] font-medium text-white/55">{label}</span>
    <span
      className={`font-mono text-[20px] font-semibold tracking-tight tabular selectable ${
        tone === "emerald" ? "text-emerald-200" : tone === "amber" ? "text-amber-200" : "text-white"
      }`}
    >
      {value}
    </span>
  </div>
);

export const TelemetryView: React.FC = () => {
  const { status, clients, hostTelemetry, clientTelemetry } = useAppStore();
  const host = status?.host;
  const client = status?.client;

  return (
    <div className="w-full px-6 pt-10 pb-6 bg-transparent flex-1 flex flex-col gap-4">
      <div className="px-1">
        <h1 className="text-[24px] font-semibold tracking-tight text-white">Network Telemetry</h1>
        <p className="text-[13px] text-white/58 mt-0.5">
          Real-time clock synchronization, round-trip latency, and packet health diagnostics.
        </p>
      </div>

      {host && (
        <>
          <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5">
            <StatCard label="Packets Sent" value={(hostTelemetry?.packets_sent ?? 0).toLocaleString()} />
            <StatCard label="Connected Speakers" value={String(clients.length)} tone="emerald" />
            <StatCard label="Uptime" value={formatUptime(host.uptime_secs)} />
            <StatCard
              label="Peak Level"
              value={`${(hostTelemetry?.peak_db ?? -120) <= -59.5 ? "−∞" : hostTelemetry!.peak_db.toFixed(1)} dBFS`}
            />
          </div>

          <div className="lg-panel rounded-[26px] overflow-hidden">
            <div className="overflow-x-auto">
              <table className="w-full border-collapse text-[12.5px]">
                <thead>
                  <tr className="border-b border-white/[0.1] bg-white/[0.04] text-[10.5px] font-semibold uppercase tracking-wider text-white/55 text-left">
                    {["Speaker", "Address", "Sync", "RTT", "Buffer", "Card Latency", "Received", "Dropped"].map(
                      (h, i) => (
                        <th key={h} className={`px-4 py-3.5 ${i >= 3 ? "text-right" : ""}`}>
                          {h}
                        </th>
                      ),
                    )}
                  </tr>
                </thead>
                <tbody className="divide-y divide-white/[0.06]">
                  {clients.length === 0 && (
                    <tr>
                      <td colSpan={8} className="px-4 py-10 text-center text-white/50">
                        No speakers connected yet.
                      </td>
                    </tr>
                  )}
                  {clients.map((c) => (
                    <tr key={c.id} className="hover:bg-white/[0.05] transition-colors">
                      <td className="px-4 py-3 font-medium text-white">{c.name}</td>
                      <td className="px-4 py-3 font-mono text-[11.5px] text-white/62 selectable">{c.addr}</td>
                      <td className="px-4 py-3">
                        <span
                          className={`inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10.5px] font-medium ${
                            c.synced ? "lg-tint-emerald text-emerald-100" : "lg-tint-amber text-amber-100"
                          }`}
                        >
                          <span
                            className={`w-1.5 h-1.5 rounded-full ${
                              c.synced ? "bg-emerald-300 shadow-[0_0_6px_rgba(56,229,167,0.9)]" : "bg-amber-300 animate-pulse"
                            }`}
                          />
                          {c.synced ? "Locked" : "Syncing"}
                        </span>
                      </td>
                      <td className="px-4 py-3 font-mono text-[11.5px] text-white/88 text-right tabular">
                        {c.rtt_ms.toFixed(1)} ms
                      </td>
                      <td className="px-4 py-3 font-mono text-[11.5px] text-white/88 text-right tabular">
                        {c.buffer_ms.toFixed(0)} ms
                      </td>
                      <td className="px-4 py-3 font-mono text-[11.5px] text-white/65 text-right tabular">
                        {c.output_latency_ms === null ? "—" : `${c.output_latency_ms.toFixed(1)} ms`}
                      </td>
                      <td className="px-4 py-3 font-mono text-[11.5px] text-white/88 text-right tabular">
                        {c.packets_received.toLocaleString()}
                      </td>
                      <td
                        className={`px-4 py-3 font-mono text-[11.5px] text-right tabular ${
                          c.packets_dropped > 0 ? "text-amber-200" : "text-white/55"
                        }`}
                      >
                        {c.packets_dropped.toLocaleString()}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
          {clients.length > 0 && (
            <div className="lg-panel rounded-[26px] p-5 flex flex-col gap-3">
              <div>
                <h2 className="text-[15px] font-semibold text-white">Sync Health Troubleshooter</h2>
                <p className="text-[11.5px] text-white/50">Automated per-speaker diagnostics with plain-English tips.</p>
              </div>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                {clients.map((c) => {
                  const diag = diagnoseSpeaker(c);
                  const badgeCls =
                    diag.tone === "emerald"
                      ? "lg-tint-emerald text-emerald-100"
                      : diag.tone === "amber"
                        ? "lg-tint-amber text-amber-100"
                        : "lg-tint-rose text-rose-100";
                  const Icon =
                    diag.tone === "emerald" ? CheckCircle2 : diag.tone === "amber" ? Info : AlertTriangle;
                  return (
                    <div key={c.id} className="lg-card rounded-[18px] p-4 flex flex-col gap-2">
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[13.5px] font-semibold text-white truncate">{c.name}</span>
                        <span className={`inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10.5px] font-medium shrink-0 ${badgeCls}`}>
                          <Icon className="w-3 h-3" />
                          {diag.grade}
                        </span>
                      </div>
                      <ul className="flex flex-col gap-1 text-[11.5px] text-white/68 list-disc pl-4">
                        {diag.tips.map((tip, i) => (
                          <li key={i}>{tip}</li>
                        ))}
                      </ul>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </>
      )}

      {client && (
        <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5">
          <StatCard
            label="Sync State"
            value={(clientTelemetry?.state ?? client.sync_state).toUpperCase()}
            tone={client.ready ? "emerald" : "amber"}
          />
          <StatCard label="Clock Offset" value={`${client.offset_ms.toFixed(2)} ms`} />
          <StatCard label="Round Trip" value={`${client.rtt_ms.toFixed(2)} ms`} />
          <StatCard label="Clock Drift" value={`${client.drift_ms_per_sec.toFixed(3)} ms/s`} />
          <StatCard label="Buffered Audio" value={`${client.buffer_ms.toFixed(0)} ms`} />
          <StatCard
            label="Card Latency"
            value={client.output_latency_ms === null ? "—" : `${client.output_latency_ms.toFixed(1)} ms`}
          />
          <StatCard label="Packets Received" value={client.packets_received.toLocaleString()} />
          <StatCard
            label="Late Skipped"
            value={client.late_drops.toLocaleString()}
            tone={client.late_drops > 0 ? "amber" : "default"}
          />
        </div>
      )}

      {!host && !client && (
        <div className="lg-card rounded-[24px] border-dashed px-6 py-12 text-center text-[13px] text-white/55">
          Live telemetry appears automatically while hosting or connected to a session.
        </div>
      )}
    </div>
  );
};
