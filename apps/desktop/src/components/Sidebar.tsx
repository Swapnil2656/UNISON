import React from "react";
import { Activity, Gauge, SlidersHorizontal, Zap } from "lucide-react";
import { formatUptime, spacedCode, useAppStore, type View } from "../store/useAppStore";

const NavItem: React.FC<{ active: boolean; onClick: () => void; icon: React.ReactNode; label: string; disabled?: boolean }> = ({
  active,
  onClick,
  icon,
  label,
  disabled,
}) => (
  <button
    type="button"
    onClick={onClick}
    disabled={disabled}
    className={`w-full text-left px-3 py-2 font-mono text-xs uppercase tracking-wider font-bold flex items-center gap-2 border-2 transition-all ${
      active ? "bg-acid text-acid-ink border-ink neo-shadow-sm" : "border-transparent text-moss hover:border-ink hover:text-ink"
    }`}
  >
    {icon}
    {label}
  </button>
);

export const Sidebar: React.FC = () => {
  const { view, setView, status, clients, autoAlign, busy } = useAppStore();
  const mode = status?.mode ?? "idle";
  const go = (v: View) => () => setView(v);

  return (
    <aside className="fixed left-0 top-[68px] bottom-8 w-64 bg-fog border-r-2 border-ink p-4 flex flex-col justify-between overflow-y-auto">
      <div className="flex flex-col gap-4">
        <div className="border-b-2 border-ink pb-2">
          <span className="font-display text-sm tracking-tight">CONTROL RACK</span>
        </div>
        <nav className="flex flex-col gap-2">
          <NavItem active={view === "engine"} onClick={go("engine")} icon={<Activity className="w-4 h-4" />} label="Audio engine" />
          <NavItem
            active={view === "matrix"}
            onClick={go("matrix")}
            icon={<SlidersHorizontal className="w-4 h-4" />}
            label="Speaker matrix"
            disabled={mode !== "host"}
          />
          <NavItem
            active={view === "telemetry"}
            onClick={go("telemetry")}
            icon={<Gauge className="w-4 h-4" />}
            label="Net telemetry"
            disabled={mode !== "host" && mode !== "client"}
          />
          <button
            type="button"
            onClick={autoAlign}
            disabled={mode !== "host" || busy === "align"}
            className="w-full text-left px-3 py-2 font-mono text-xs uppercase tracking-wider font-bold flex items-center gap-2 border-2 border-ink bg-white neo-shadow-sm neo-press mt-2"
            title="Delay every speaker to match the slowest sound card, so all are heard together"
          >
            <Zap className="w-4 h-4" />
            {busy === "align" ? "Aligning…" : "Auto-align speakers"}
          </button>
        </nav>
      </div>

      <div className="bg-ink text-paper p-3 font-mono text-[11px] flex flex-col gap-1.5 neo-shadow-sm">
        <span className="text-acid font-bold tracking-wider">SESSION</span>
        {status?.host ? (
          <>
            <Row label="CODE" value={spacedCode(status.host.code)} />
            <Row label="SPEAKERS" value={String(clients.length)} />
            <Row label="UPTIME" value={formatUptime(status.host.uptime_secs)} />
          </>
        ) : status?.client ? (
          <>
            <Row label="CODE" value={spacedCode(status.client.code)} />
            <Row label="CLOCK" value={status.client.ready ? "LOCKED" : "SYNCING"} />
            <Row label="OFFSET" value={`${status.client.offset_ms.toFixed(2)} MS`} />
          </>
        ) : (
          <span className="text-paper/70">No session. Host one, or join with a code.</span>
        )}
      </div>
    </aside>
  );
};

const Row: React.FC<{ label: string; value: string }> = ({ label, value }) => (
  <div className="flex justify-between gap-2">
    <span className="text-paper/60">{label}</span>
    <span className="font-bold selectable">{value}</span>
  </div>
);
