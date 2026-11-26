import React from "react";
import { AlertTriangle } from "lucide-react";
import { useAppStore } from "../store/useAppStore";

export const ConfirmModal: React.FC = () => {
  const { confirm, closeConfirm } = useAppStore();
  if (!confirm) return null;
  return (
    <div className="fixed inset-0 z-50 bg-ink/60 flex items-center justify-center p-6" onClick={closeConfirm}>
      <div
        role="dialog"
        aria-modal="true"
        className="bg-paper border-2 border-ink neo-shadow max-w-md w-full p-6 flex flex-col gap-4"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-3">
          <span className={`w-9 h-9 flex items-center justify-center border-2 border-ink ${confirm.destructive ? "bg-alert" : "bg-acid"}`}>
            <AlertTriangle className={`w-5 h-5 ${confirm.destructive ? "text-white" : "text-ink"}`} />
          </span>
          <h2 className="font-display text-lg uppercase tracking-tight">{confirm.title}</h2>
        </div>
        <p className="font-body text-sm text-moss">{confirm.message}</p>
        <div className="flex justify-end gap-3 pt-2">
          <button
            type="button"
            onClick={closeConfirm}
            className="px-4 py-2 border-2 border-ink bg-white font-mono text-xs font-bold uppercase neo-shadow-sm neo-press"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={() => {
              closeConfirm();
              confirm.onConfirm();
            }}
            className={`px-4 py-2 border-2 border-ink font-mono text-xs font-bold uppercase neo-shadow-sm neo-press ${
              confirm.destructive ? "bg-alert text-white" : "bg-acid text-acid-ink"
            }`}
          >
            {confirm.confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
};
