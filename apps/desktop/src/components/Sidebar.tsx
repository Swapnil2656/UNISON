import React, { useState } from "react";
import {
  Activity,
  Check,
  Compass,
  Copy,
  Gauge,
  HelpCircle,
  ListMusic,
  Lock,
  QrCode,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react";
import { formatUptime, spacedCode, useAppStore, type View } from "../store/useAppStore";
import { QrCodeModal } from "./QrCodeModal";

const NavItem: React.FC<{
  active: boolean;
  expanded: boolean;
  onClick: () => void;
  icon: React.ReactNode;
  label: string;
  badge?: number;
}> = ({ active, expanded, onClick, icon, label, badge }) => (
  <button
    type="button"
    title={expanded ? undefined : label}
    aria-label={label}
    onClick={onClick}
    className={`relative w-full h-11 border-b border-[#262626] flex items-center transition-colors ${
      expanded ? "px-4 justify-between gap-2" : "px-0 justify-center"
    } text-[12px] font-mono uppercase tracking-[0.08em] ${
      active
        ? "bg-white text-black font-bold"
        : "bg-black text-white/75 hover:bg-[#111111] hover:text-white"
    }`}
  >
    <span className={`flex items-center min-w-0 ${expanded ? "gap-2.5" : "justify-center"}`}>
      {icon}
      {expanded && <span className="truncate whitespace-nowrap">{label}</span>}
    </span>
    {badge !== undefined && badge > 0 && (
      expanded ? (
        <span
          className={`px-1.5 py-0.5 text-[10px] font-bold tabular ${
            active ? "bg-black text-white" : "border border-[#404040] text-white"
          }`}
        >
          {badge}
        </span>
      ) : (
        <span
          className={`keep-round absolute top-2 right-2.5 min-w-[14px] h-[14px] px-0.5 rounded-full text-[9px] font-bold leading-[14px] text-center tabular ${
            active ? "bg-black text-white" : "bg-[#22e58b] text-black"
          }`}
        >
          {badge}
        </span>
      )
    )}
  </button>
);

interface SidebarProps {
  open: boolean;
  onMouseEnter: () => void;
  onMouseLeave: () => void;
  onPinChange?: (pinned: boolean) => void;
}

export const Sidebar: React.FC<SidebarProps> = ({ open, onMouseEnter, onMouseLeave, onPinChange }) => {
  const {
    view,
    setView,
    status,
    clients,
    queue,
    autoAlign,
    busy,
    appInfo,
    localAddresses,
    copyCode,
    setShowOnboarding,
  } = useAppStore();

  const [copied, setCopied] = useState(false);
  const [showQr, setShowQr] = useState(false);
  const mode = status?.mode ?? "idle";
  const host = status?.host;
  const client = status?.client;
  const activeCode = host?.code ?? client?.code;
  const isEncrypted = Boolean(host?.encrypted ?? client?.encrypted);

  const go = (v: View) => () => setView(v);

  const handleCopy = async () => {
    if (await copyCode()) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    }
  };

  const openQr = () => {
    setShowQr(true);
    onPinChange?.(true);
  };
  const closeQr = () => {
    setShowQr(false);
    onPinChange?.(false);
  };

  return (
    <aside
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className={`fixed left-0 top-0 bottom-0 z-30 bg-[#000000] flex flex-col overflow-hidden transition-[width] duration-200 ease-out ${
        open ? "w-[220px]" : "w-[64px]"
      }`}
    >
      {/* macOS traffic light zone — no vertical border so lights are completely unobstructed */}
      <div data-tauri-drag-region className="h-[46px] shrink-0 border-b border-[#262626]" />

      {/* Brand Block */}
      <div
        className={`py-4 border-b border-r border-[#262626] flex items-center ${
          open ? "px-4 gap-3" : "px-0 justify-center"
        }`}
      >
        <img
          src="/unison-mark.png"
          alt="Unison"
          className={`object-contain shrink-0 transition-all duration-200 ${
            open ? "w-12 h-12" : "w-11 h-11"
          }`}
        />
        {open && (
          <div className="min-w-0 whitespace-nowrap">
            <div className="text-[24px] font-bold tracking-tight text-white leading-none">UNISON</div>
            <div className="font-mono text-[10.5px] uppercase tracking-[0.16em] text-white/45 mt-1">
              Audio Sync
            </div>
          </div>
        )}
      </div>

      {/* Navigation Grid */}
      <nav className="flex-1 flex flex-col overflow-y-auto overflow-x-hidden border-r border-[#262626]">
        {open && (
          <div className="px-4 py-2 border-b border-[#262626] bg-[#080808] font-mono text-[9.5px] uppercase tracking-[0.16em] text-white/45 whitespace-nowrap">
            Navigation
          </div>
        )}
        <NavItem
          expanded={open}
          active={view === "engine"}
          onClick={go("engine")}
          icon={<Activity className="w-4 h-4 shrink-0" />}
          label={mode === "host" ? "Live Room" : mode === "client" ? "Listening" : "Home"}
        />
        <NavItem
          expanded={open}
          active={view === "matrix" || view === "dj"}
          onClick={go("dj")}
          icon={<SlidersHorizontal className="w-4 h-4 shrink-0" />}
          label="Sound"
          badge={mode === "host" ? clients.length : undefined}
        />
        <NavItem
          expanded={open}
          active={view === "queue"}
          onClick={go("queue")}
          icon={<ListMusic className="w-4 h-4 shrink-0" />}
          label="Queue"
          badge={queue.items.length || undefined}
        />
        <NavItem
          expanded={open}
          active={view === "community"}
          onClick={go("community")}
          icon={<Compass className="w-4 h-4 shrink-0" />}
          label="Community"
        />
        <NavItem
          expanded={open}
          active={view === "telemetry"}
          onClick={go("telemetry")}
          icon={<Gauge className="w-4 h-4 shrink-0" />}
          label="Health"
        />

        {open ? (
          <div className="px-4 py-2 border-b border-[#262626] bg-[#080808] font-mono text-[9.5px] uppercase tracking-[0.16em] text-white/45 mt-auto whitespace-nowrap">
            Controls
          </div>
        ) : (
          <div className="mt-auto border-t border-[#262626]" />
        )}

        {mode === "host" && (
          <button
            type="button"
            title={open ? undefined : "Auto-Align"}
            aria-label="Auto-Align"
            onClick={autoAlign}
            disabled={busy === "align" || clients.length === 0}
            className={`w-full h-10 border-b border-[#262626] flex items-center text-[11px] font-mono uppercase tracking-[0.08em] text-white/75 hover:bg-[#111111] disabled:opacity-35 ${
              open ? "px-4 gap-2" : "px-0 justify-center"
            }`}
          >
            <Sparkles className="w-4 h-4 shrink-0 text-[#22e58b]" />
            {open && <span className="whitespace-nowrap">{busy === "align" ? "Aligning…" : "Auto-Align"}</span>}
          </button>
        )}

        <button
          type="button"
          title={open ? undefined : "Guide"}
          aria-label="Guide"
          onClick={() => setShowOnboarding(true)}
          className={`w-full h-10 border-b border-[#262626] flex items-center text-[11px] font-mono uppercase tracking-[0.08em] text-white/60 hover:bg-[#111111] hover:text-white ${
            open ? "px-4 gap-2" : "px-0 justify-center"
          }`}
        >
          <HelpCircle className="w-4 h-4 shrink-0" />
          {open && <span className="whitespace-nowrap">Guide</span>}
        </button>
      </nav>

      {/* Bottom Status Cell (aligned flush with the 96px bottom player bar) */}
      <div
        className={`h-[96px] shrink-0 bg-[#000000] border-r border-[#262626] flex flex-col justify-center gap-1 ${
          open ? "px-4" : "px-0 items-center"
        }`}
        title={
          open
            ? undefined
            : host
              ? `Live · ${spacedCode(host.code)}`
              : client
                ? client.ready
                  ? `In Sync · ${spacedCode(client.code)}`
                  : `Syncing · ${spacedCode(client.code)}`
                : "Idle"
        }
      >
        <div className={`flex items-center gap-2 ${open ? "justify-between" : "justify-center"}`}>
          <span className="inline-flex items-center gap-2 font-mono text-[10.5px] uppercase tracking-[0.1em] text-white">
            <span
              className={`keep-round w-2.5 h-2.5 rounded-full shrink-0 ${
                host
                  ? "bg-[#22e58b]"
                  : client
                    ? client.connected && client.ready
                      ? "bg-[#22e58b]"
                      : "bg-[#ff9f0a]"
                    : "bg-[#555555]"
              }`}
            />
            {open && (host ? "Live" : client ? (client.ready ? "In Sync" : "Syncing") : "Idle")}
          </span>
          {open && isEncrypted && <Lock className="w-3 h-3 text-[#22e58b]" />}
        </div>

        {open &&
          (activeCode ? (
            <div className="flex items-center justify-between gap-2">
              <button
                type="button"
                onClick={handleCopy}
                className="font-mono text-[11px] text-white/75 hover:text-white flex items-center gap-1.5 whitespace-nowrap"
              >
                {copied ? <Check className="w-3 h-3 text-[#22e58b]" /> : <Copy className="w-3 h-3" />}
                {copied ? "COPIED" : spacedCode(activeCode)}
              </button>
              <div className="flex items-center gap-2">
                {host && (
                  <span className="font-mono text-[10px] text-white/45 tabular">
                    {formatUptime(host.uptime_secs)}
                  </span>
                )}
                <button
                  type="button"
                  onClick={openQr}
                  className="text-white/60 hover:text-white"
                  title="QR code"
                >
                  <QrCode className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          ) : (
            <div className="font-mono text-[10px] text-white/40 truncate">
              {appInfo?.device_name ?? "This computer"}
            </div>
          ))}
      </div>

      {showQr && activeCode && (
        <QrCodeModal code={activeCode} address={localAddresses[0]} onClose={closeQr} />
      )}
    </aside>
  );
};
