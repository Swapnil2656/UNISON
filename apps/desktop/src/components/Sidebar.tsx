import React, { useState } from "react";
import { Activity, AudioWaveform, Check, Copy, Gauge, ListMusic, Lock, QrCode, SlidersHorizontal, Sparkles } from "lucide-react";
import { formatUptime, spacedCode, useAppStore, type View } from "../store/useAppStore";
import { QrCodeModal } from "./QrCodeModal";

const NavItem: React.FC<{
  active: boolean;
  onClick: () => void;
  icon: React.ReactNode;
  label: string;
  shortcut?: string;
  badge?: number;
  disabled?: boolean;
}> = ({ active, onClick, icon, label, shortcut, badge, disabled }) => (
  <button
    type="button"
    onClick={onClick}
    disabled={disabled}
    className={`group w-full h-10 px-3 rounded-full flex items-center justify-between gap-2 text-[13px] font-medium transition-all duration-150 ${
      active
        ? "lg-active-pill text-white"
        : "text-white/66 hover:text-white hover:bg-white/[0.08] border border-transparent"
    } disabled:opacity-35 disabled:hover:bg-transparent disabled:hover:text-white/66`}
  >
    <span className="flex items-center gap-2.5 min-w-0">
      <span className={active ? "text-white" : "text-white/55 group-hover:text-white/85"}>{icon}</span>
      <span className="truncate">{label}</span>
    </span>
    <span className="flex items-center gap-1.5 shrink-0">
      {badge !== undefined && badge > 0 && (
        <span className="min-w-[20px] h-[20px] px-1.5 rounded-full bg-white/[0.18] border border-white/[0.22] text-white text-[10.5px] font-semibold tabular flex items-center justify-center">
          {badge}
        </span>
      )}
      {shortcut && !disabled && (
        <span className="text-[10px] font-medium text-white/30 group-hover:text-white/48">{shortcut}</span>
      )}
    </span>
  </button>
);

export const Sidebar: React.FC = () => {
  const { view, setView, status, clients, queue, autoAlign, busy, appInfo, localAddresses, copyCode } = useAppStore();
  const [copied, setCopied] = useState(false);
  const [showQr, setShowQr] = useState(false);
  const mode = status?.mode ?? "idle";
  const go = (v: View) => () => setView(v);
  const mod = appInfo?.platform === "windows" || appInfo?.platform === "linux" ? "Ctrl+" : "⌘";
  const host = status?.host;
  const client = status?.client;
  const activeCode = host?.code ?? client?.code;
  const isEncrypted = Boolean(host?.encrypted ?? client?.encrypted);

  const footerStateText = host
    ? host.transport && !host.transport.playing
      ? "Paused"
      : "Streaming 48 kHz PCM"
    : client
      ? client.connected
        ? client.ready
          ? "Synchronized"
          : "Matching clocks"
        : "Disconnected"
      : mode === "starting"
        ? "Starting engine…"
        : "Ready";

  const footerDotColor = host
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

  const handleCopy = async () => {
    if (await copyCode()) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    }
  };

  return (
    <aside className="lg-chrome fixed left-3 top-3 bottom-3 w-[228px] z-30 rounded-[26px] flex flex-col overflow-hidden">
      {/* Native macOS traffic lights safe zone + drag area */}
      <div data-tauri-drag-region className="h-[46px] shrink-0" />

      {/* Brand Identity */}
      <div className="px-4 pb-5 flex items-center gap-3">
        <div className="w-9 h-9 rounded-[12px] bg-gradient-to-br from-white/30 via-indigo-400/50 to-cyan-300/45 p-[1px] shadow-[0_8px_22px_-6px_rgba(99,130,255,0.75)] shrink-0">
          <div className="w-full h-full rounded-[11px] bg-[#0e1226]/55 backdrop-blur-xl flex items-center justify-center">
            <AudioWaveform className="w-[18px] h-[18px] text-white" />
          </div>
        </div>
        <div className="min-w-0">
          <div className="text-[14.5px] font-semibold tracking-tight text-white leading-tight">SyncSpeaker</div>
          <div className="text-[11px] text-white/48 leading-tight truncate">
            {appInfo ? `v${appInfo.version} · Liquid Audio` : "Liquid Audio"}
          </div>
        </div>
      </div>

      {/* Navigation */}
      <div className="flex-1 px-3 flex flex-col gap-5 overflow-y-auto">
        <div className="flex flex-col gap-1">
          <div className="px-3 pb-1 text-[10px] font-semibold uppercase tracking-[0.12em] text-white/40">
            Workspace
          </div>
          <NavItem
            active={view === "engine"}
            onClick={go("engine")}
            icon={<Activity className="w-[15px] h-[15px]" />}
            label={mode === "host" ? "Host Stage" : mode === "client" ? "Receiver" : "Audio Engine"}
            shortcut={`${mod}1`}
          />
          <NavItem
            active={view === "matrix"}
            onClick={go("matrix")}
            icon={<SlidersHorizontal className="w-[15px] h-[15px]" />}
            label="Speaker Matrix"
            badge={mode === "host" ? clients.length : undefined}
            shortcut={`${mod}2`}
            disabled={mode !== "host"}
          />
          <NavItem
            active={view === "queue"}
            onClick={go("queue")}
            icon={<ListMusic className="w-[15px] h-[15px]" />}
            label="Queue & Music"
            badge={mode === "host" || mode === "client" ? queue.items.length : undefined}
            shortcut={`${mod}3`}
            disabled={mode !== "host" && mode !== "client"}
          />
          <NavItem
            active={view === "telemetry"}
            onClick={go("telemetry")}
            icon={<Gauge className="w-[15px] h-[15px]" />}
            label="Telemetry"
            shortcut={`${mod}4`}
            disabled={mode !== "host" && mode !== "client"}
          />
        </div>

        {mode === "host" && (
          <div className="flex flex-col gap-1.5">
            <div className="px-3 pb-0.5 text-[10px] font-semibold uppercase tracking-[0.12em] text-white/40">
              Room Tuning
            </div>
            <button
              type="button"
              onClick={autoAlign}
              disabled={busy === "align" || clients.length === 0}
              className="lg-btn w-full h-9 px-3 rounded-full flex items-center justify-center gap-2 text-[12px] font-medium"
              title="Delay every speaker to match the slowest sound card so the room plays in unison"
            >
              <Sparkles className={`w-3.5 h-3.5 text-cyan-200 ${busy === "align" ? "animate-pulse" : ""}`} />
              {busy === "align" ? "Aligning…" : "Auto-Align Room"}
            </button>
          </div>
        )}
      </div>

      {/* Bottom Live Session & Device Status Cards */}
      <div className="p-3 flex flex-col gap-2">
        <div className="lg-card rounded-[18px] p-3.5 flex flex-col gap-2">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[10px] font-semibold uppercase tracking-[0.1em] text-white/50">Session</span>
            <span className="inline-flex items-center gap-1.5 text-[10.5px] font-medium text-white/80">
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  host
                    ? "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]"
                    : client
                      ? client.connected
                        ? client.ready
                          ? "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]"
                          : "bg-amber-300 animate-pulse"
                        : "bg-rose-400"
                      : "bg-white/35"
                }`}
              />
              {host
                ? "Hosting"
                : client
                  ? client.connected
                    ? client.ready
                      ? "Locked"
                      : "Syncing"
                    : "Offline"
                  : "Idle"}
            </span>
          </div>

          {host ? (
            <div className="flex flex-col gap-1.5 pt-0.5 text-[11px]">
              <Row label="Code" value={spacedCode(host.code)} mono />
              <Row label="Speakers" value={String(clients.length)} mono />
              <Row label="Uptime" value={formatUptime(host.uptime_secs)} mono />
            </div>
          ) : client ? (
            <div className="flex flex-col gap-1.5 pt-0.5 text-[11px]">
              <Row label="Code" value={spacedCode(client.code)} mono />
              <Row
                label="Offset"
                value={`${client.offset_ms >= 0 ? "+" : ""}${client.offset_ms.toFixed(2)} ms`}
                mono
              />
              <Row label="Buffer" value={`${client.buffer_ms.toFixed(0)} ms`} mono />
            </div>
          ) : (
            <p className="text-[11px] text-white/48 leading-relaxed">
              Host this computer&apos;s sound or join a room with a 5-digit code.
            </p>
          )}

          {activeCode && (
            <div className="flex items-center gap-1.5 pt-1">
              <button
                type="button"
                onClick={handleCopy}
                className="lg-btn flex-1 h-7 px-2.5 rounded-full flex items-center justify-center gap-1.5 text-[10.5px] font-medium"
                title="Copy session code"
              >
                {copied ? (
                  <>
                    <Check className="w-3 h-3 text-emerald-300" />
                    <span className="text-emerald-200">Copied</span>
                  </>
                ) : (
                  <>
                    <Copy className="w-3 h-3 text-white/65" />
                    <span>Copy Code</span>
                  </>
                )}
              </button>
              <button
                type="button"
                onClick={() => setShowQr(true)}
                className="lg-btn h-7 w-7 rounded-full flex items-center justify-center shrink-0"
                title="Show QR code & join link"
              >
                <QrCode className="w-3.5 h-3.5 text-white/85" />
              </button>
            </div>
          )}

          {isEncrypted && (
            <div
              className="inline-flex items-center justify-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-medium lg-tint-emerald text-emerald-100"
              title="Audio and controls encrypted with X25519 + ChaCha20-Poly1305"
            >
              <Lock className="w-2.5 h-2.5" />
              Encrypted
            </div>
          )}
        </div>

        {/* Device & Engine Status Card (moved from bottom bars) */}
        <div className="lg-card rounded-[16px] px-3 py-2.5 flex flex-col gap-1.5 text-[10.5px] text-white/58 tabular">
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 text-white/85 font-medium truncate">
              <span className={`w-1.5 h-1.5 rounded-full shrink-0 ${footerDotColor}`} />
              <span className="truncate">{footerStateText}</span>
            </span>
            {host ? (
              <span className="font-mono text-[10px] text-white/55 shrink-0">
                {host.audio.packets_sent.toLocaleString()} pkts
              </span>
            ) : client ? (
              <span className="font-mono text-[10px] text-white/55 shrink-0">
                {client.buffer_ms.toFixed(0)} ms
              </span>
            ) : null}
          </div>

          <div className="flex items-center gap-1.5 min-w-0">
            <span className="w-1.5 h-1.5 rounded-full bg-cyan-300 shrink-0" />
            <span className="text-white/88 font-medium truncate">{appInfo?.device_name ?? "—"}</span>
          </div>

          <div className="font-mono text-[10px] text-white/52 selectable truncate">
            {localAddresses.join(", ") || "No network"}
          </div>

          {(host?.output_device || client?.output_device) && (
            <div className="text-[10px] text-white/48 truncate">
              {host?.output_device ?? client?.output_device}
            </div>
          )}

          <div className="font-mono text-[10px] text-white/45 pt-0.5 border-t border-white/[0.08]">
            TCP 4953 · Protocol v{appInfo?.protocol_version ?? "—"}
          </div>
        </div>
      </div>
      {showQr && activeCode && (
        <QrCodeModal code={activeCode} address={localAddresses[0]} onClose={() => setShowQr(false)} />
      )}
    </aside>
  );
};

const Row: React.FC<{ label: string; value: string; mono?: boolean }> = ({ label, value, mono }) => (
  <div className="flex items-center justify-between gap-2">
    <span className="text-white/48">{label}</span>
    <span className={`text-white/95 font-medium selectable tabular ${mono ? "font-mono text-[10.5px]" : ""}`}>
      {value}
    </span>
  </div>
);
