import React, { useEffect, useState } from "react";
import QRCode from "qrcode";
import { Check, Copy, X } from "lucide-react";
import * as api from "../lib/api";
import { spacedCode } from "../store/useAppStore";

interface Props {
  code: string;
  address?: string;
  onClose: () => void;
}

export const QrCodeModal: React.FC<Props> = ({ code, address, onClose }) => {
  const [dataUrl, setDataUrl] = useState<string>("");
  const [copied, setCopied] = useState(false);

  const link = address
    ? `syncspeaker://join?code=${encodeURIComponent(code)}&host=${encodeURIComponent(address)}`
    : `syncspeaker://join?code=${encodeURIComponent(code)}`;

  useEffect(() => {
    QRCode.toDataURL(link, {
      width: 240,
      margin: 2,
      color: { dark: "#0a0d1a", light: "#ffffff" },
    })
      .then(setDataUrl)
      .catch(() => {});
  }, [link]);

  const copy = async () => {
    await api.copyText(link);
    setCopied(true);
    setTimeout(() => setCopied(false), 1600);
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/60 backdrop-blur-md flex items-center justify-center p-4"
      onClick={onClose}
    >
      <div
        className="lg-panel rounded-[26px] p-6 w-full max-w-[340px] flex flex-col items-center gap-4 animate-modal-pop"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="w-full flex items-center justify-between">
          <div>
            <div className="text-[15px] font-semibold text-white">Join via QR Code</div>
            <div className="text-[11.5px] text-white/50">Scan on another device or share the link.</div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="lg-btn h-8 w-8 rounded-full flex items-center justify-center"
            title="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="bg-white rounded-[18px] p-3 shadow-lg">
          {dataUrl ? (
            <img src={dataUrl} alt={`QR code for session ${code}`} className="w-[216px] h-[216px] block" />
          ) : (
            <div className="w-[216px] h-[216px] flex items-center justify-center text-xs text-slate-500">
              Generating…
            </div>
          )}
        </div>

        <div className="text-center">
          <div className="text-[11px] uppercase tracking-wider text-white/45">Session Code</div>
          <div className="font-mono text-[24px] font-bold tracking-[0.14em] text-white tabular">
            {spacedCode(code)}
          </div>
          <div className="text-[10.5px] font-mono text-white/42 mt-1 break-all selectable">{link}</div>
        </div>

        <button
          type="button"
          onClick={copy}
          className="lg-btn-primary w-full h-9 rounded-full text-[12.5px] font-semibold flex items-center justify-center gap-1.5"
        >
          {copied ? (
            <>
              <Check className="w-3.5 h-3.5" />
              Copied Join Link
            </>
          ) : (
            <>
              <Copy className="w-3.5 h-3.5" />
              Copy Join Link
            </>
          )}
        </button>
      </div>
    </div>
  );
};
