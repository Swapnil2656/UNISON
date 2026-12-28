import React, { useState } from "react";
import { Check, Copy, Lock, QrCode, Radio } from "lucide-react";
import { spacedCode, useAppStore } from "../store/useAppStore";
import { QrCodeModal } from "./QrCodeModal";

export const Header: React.FC = () => {
  const { status, view, copyCode, localAddresses } = useAppStore();
  const [copied, setCopied] = useState(false);
  const [showQr, setShowQr] = useState(false);
  const mode = status?.mode ?? "idle";

  const title =
    view === "matrix"
      ? "Speaker Matrix"
      : view === "queue"
        ? "Queue & Music"
        : view === "telemetry"
          ? "Network Telemetry"
          : mode === "host"
            ? "Now Hosting"
            : mode === "client"
              ? status?.client?.host_name ?? "Speaker"
              : "SyncSpeaker";

  const badge =
    mode === "host"
      ? { dot: "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]", text: "Live", cls: "lg-tint-emerald text-emerald-100" }
      : mode === "client"
        ? !status?.client?.connected
          ? { dot: "bg-rose-400", text: "Disconnected", cls: "lg-tint-rose text-rose-100" }
          : status.client.ready
            ? { dot: "bg-emerald-300 shadow-[0_0_8px_rgba(56,229,167,0.9)]", text: "In Sync", cls: "lg-tint-emerald text-emerald-100" }
            : { dot: "bg-amber-300 animate-pulse", text: "Syncing", cls: "lg-tint-amber text-amber-100" }
        : mode === "starting"
          ? { dot: "bg-indigo-300 animate-pulse", text: "Starting…", cls: "lg-card text-indigo-100" }
          : null;

  const activeCode = status?.host?.code ?? status?.client?.code;
  const isEncrypted = Boolean(status?.host?.encrypted ?? status?.client?.encrypted);

  const handleCopy = async () => {
    if (await copyCode()) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    }
  };

  return (
    <>
    <header
      data-tauri-drag-region
      className="lg-chrome fixed top-3 left-[256px] right-4 h-[48px] z-30 rounded-full flex items-center justify-between px-5"
    >
      <div className="flex items-center gap-3 pointer-events-none min-w-0">
        <h1 className="text-[14px] font-semibold tracking-tight text-white truncate">{title}</h1>
        {badge && (
          <span
            className={`inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11px] font-medium ${badge.cls}`}
          >
            <span className={`w-1.5 h-1.5 rounded-full ${badge.dot}`} />
            {badge.text}
          </span>
        )}
        {isEncrypted && (
          <span
            className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10.5px] font-medium lg-tint-emerald text-emerald-100"
            title="Audio and controls encrypted with X25519 + ChaCha20-Poly1305"
          >
            <Lock className="w-3 h-3" />
            Encrypted
          </span>
        )}
      </div>

      <div className="flex items-center gap-2">
        {activeCode && (
          <>
            <button
              type="button"
              onClick={() => setShowQr(true)}
              className="lg-btn h-8 w-8 rounded-full flex items-center justify-center"
              title="Show QR code & join link"
            >
              <QrCode className="w-3.5 h-3.5 text-white/85" />
            </button>
            <button
              type="button"
              onClick={handleCopy}
              className="lg-btn h-8 px-3.5 rounded-full flex items-center gap-1.5 text-[11.5px] font-medium tabular"
              title="Copy session code"
            >
              {copied ? (
                <>
                  <Check className="w-3.5 h-3.5 text-emerald-300" />
                  <span className="text-emerald-200">Copied</span>
                </>
              ) : (
                <>
                  <Radio className="w-3.5 h-3.5 text-cyan-200" />
                  <span className="text-white/60">Code</span>
                  <span className="font-mono font-semibold text-white tracking-wider">{spacedCode(activeCode)}</span>
                  <Copy className="w-3 h-3 text-white/55 ml-0.5" />
                </>
              )}
            </button>
          </>
        )}
      </div>
    </header>
    {showQr && activeCode && (
      <QrCodeModal code={activeCode} address={localAddresses[0]} onClose={() => setShowQr(false)} />
    )}
    </>
  );
};
