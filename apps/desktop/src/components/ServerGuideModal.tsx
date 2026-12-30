import React, { useState } from "react";
import { Check, Copy, Server, X } from "lucide-react";
import * as api from "../lib/api";

interface Props {
  onClose: () => void;
}

const REPO_URL = "https://github.com/Swapnil2656/SyncSpeaker";
const LOCAL_CMD = "cargo run -p syncspeaker-relay";

export const ServerGuideModal: React.FC<Props> = ({ onClose }) => {
  const [copiedKey, setCopiedKey] = useState<"repo" | "cmd" | null>(null);

  const copy = async (text: string, key: "repo" | "cmd") => {
    await api.copyText(text);
    setCopiedKey(key);
    setTimeout(() => setCopiedKey(null), 1600);
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/68 backdrop-blur-lg flex items-center justify-center p-4"
      onClick={onClose}
    >
      <div
        className="lg-panel rounded-[28px] w-full max-w-[500px] max-h-[86vh] overflow-hidden flex flex-col animate-modal-pop"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="px-6 pt-5 pb-3 flex items-start justify-between gap-3 shrink-0">
          <div className="flex items-center gap-3">
            <div className="lg-card w-10 h-10 rounded-2xl flex items-center justify-center text-amber-200 shrink-0">
              <Server className="w-5 h-5" />
            </div>
            <div>
              <h2 className="text-[17px] font-semibold tracking-tight text-white">Add Your Own Server</h2>
              <p className="text-[12px] text-white/55">Simple 4-step guide (no coding needed).</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="lg-btn h-8 w-8 rounded-full flex items-center justify-center shrink-0"
            title="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="px-6 pb-4 overflow-y-auto min-h-0 flex-1 flex flex-col gap-3">
          <div className="lg-card rounded-[16px] p-3 text-[12px] text-white/75 leading-relaxed">
            <strong className="text-white font-semibold">Good news:</strong> You don&apos;t need to do this! Unison
            already includes a free built-in server. Only follow these steps if you want a private one just for your group.
          </div>

          <div className="flex flex-col gap-2 text-[12.5px] text-white/82">
            {/* Step 1: How to create the copy */}
            <div className="lg-card rounded-[18px] p-3 flex gap-3 items-start">
              <span className="w-6 h-6 rounded-full bg-amber-500/25 border border-amber-300/35 text-amber-100 text-[11px] font-semibold flex items-center justify-center shrink-0">
                1
              </span>
              <div className="flex-1 min-w-0 flex flex-col gap-1.5">
                <div className="font-semibold text-white">Make your own copy on GitHub</div>
                <div className="text-[11.5px] text-white/58 leading-snug">
                  Open the link below, sign in to GitHub, and click <strong className="text-white/90">Fork</strong> (top right) →{" "}
                  <strong className="text-white/90">Create fork</strong>. This copies all server files automatically
                  (<span className="font-mono text-amber-200/90">deploy/hf-space</span>: Dockerfile, Cargo.toml, src/).
                </div>
                <div className="lg-well rounded-full pl-3 pr-1 h-8 flex items-center justify-between gap-2">
                  <code className="font-mono text-[10.5px] text-amber-100 truncate selectable">{REPO_URL}</code>
                  <button
                    type="button"
                    onClick={() => copy(REPO_URL, "repo")}
                    className="lg-btn h-6 px-2.5 rounded-full text-[10.5px] font-medium flex items-center gap-1 shrink-0"
                  >
                    {copiedKey === "repo" ? <Check className="w-3 h-3 text-emerald-300" /> : <Copy className="w-3 h-3" />}
                    {copiedKey === "repo" ? "Copied" : "Copy"}
                  </button>
                </div>
              </div>
            </div>

            {/* Step 2: Render account */}
            <div className="lg-card rounded-[18px] p-3 flex gap-3 items-start">
              <span className="w-6 h-6 rounded-full bg-amber-500/25 border border-amber-300/35 text-amber-100 text-[11px] font-semibold flex items-center justify-center shrink-0">
                2
              </span>
              <div>
                <div className="font-semibold text-white">Open Render (free hosting)</div>
                <div className="text-[11.5px] text-white/58 mt-0.5 leading-snug">
                  Go to <span className="font-mono text-white/85">render.com</span>, sign in with the same GitHub account,
                  and click <strong className="text-white/90">New → Web Service</strong>.
                </div>
              </div>
            </div>

            {/* Step 3: Pick folder and deploy */}
            <div className="lg-card rounded-[18px] p-3 flex gap-3 items-start">
              <span className="w-6 h-6 rounded-full bg-amber-500/25 border border-amber-300/35 text-amber-100 text-[11px] font-semibold flex items-center justify-center shrink-0">
                3
              </span>
              <div>
                <div className="font-semibold text-white">Pick your copy &amp; deploy</div>
                <div className="text-[11.5px] text-white/58 mt-0.5 leading-snug">
                  Choose your forked <span className="font-mono text-white/80">SyncSpeaker</span> repo, pick{" "}
                  <strong className="text-white/90">Docker</strong>, set <strong className="text-white/90">Root Directory</strong>{" "}
                  to <span className="font-mono text-amber-200">deploy/hf-space</span>, choose <strong className="text-white/90">Free</strong>,
                  and click <strong className="text-white/90">Create Web Service</strong>.
                </div>
              </div>
            </div>

            {/* Step 4: Paste link */}
            <div className="lg-card rounded-[18px] p-3 flex gap-3 items-start">
              <span className="w-6 h-6 rounded-full bg-emerald-500/35 border border-emerald-300/35 text-emerald-100 text-[11px] font-semibold flex items-center justify-center shrink-0">
                4
              </span>
              <div>
                <div className="font-semibold text-white">Paste your server link</div>
                <div className="text-[11.5px] text-white/58 mt-0.5 leading-snug">
                  Wait until Render says <strong className="text-emerald-200">Live</strong>. Copy the{" "}
                  <span className="font-mono text-white/80">https://...</span> link, change{" "}
                  <span className="font-mono text-white/85">https://</span> to{" "}
                  <span className="font-mono text-emerald-200">wss://</span>, and paste it into{" "}
                  <strong className="text-white/90">Using your own server?</strong> on both computers.
                </div>
              </div>
            </div>
          </div>

          <div className="flex flex-col gap-1.5 pt-2 border-t border-white/[0.08]">
            <span className="text-[11px] font-medium text-white/55">Or run it on your own computer:</span>
            <div className="lg-well rounded-full pl-3.5 pr-1.5 h-9 flex items-center justify-between gap-2">
              <code className="font-mono text-[11.5px] text-amber-100 truncate selectable">{LOCAL_CMD}</code>
              <button
                type="button"
                onClick={() => copy(LOCAL_CMD, "cmd")}
                className="lg-btn h-7 px-3 rounded-full text-[11px] font-medium flex items-center gap-1 shrink-0"
              >
                {copiedKey === "cmd" ? <Check className="w-3 h-3 text-emerald-300" /> : <Copy className="w-3 h-3" />}
                {copiedKey === "cmd" ? "Copied" : "Copy"}
              </button>
            </div>
          </div>
        </div>

        <div className="px-6 py-3.5 border-t border-white/[0.08] flex justify-end shrink-0">
          <button
            type="button"
            onClick={onClose}
            className="lg-btn h-9 px-6 rounded-full text-[12.5px] font-medium shrink-0"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
};
