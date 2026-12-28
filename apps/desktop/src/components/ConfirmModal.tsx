import React from "react";
import { AlertTriangle } from "lucide-react";
import { useAppStore } from "../store/useAppStore";

export const ConfirmModal: React.FC = () => {
  const { confirm, closeConfirm } = useAppStore();
  if (!confirm) return null;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/45 backdrop-blur-lg flex items-center justify-center p-6"
      onClick={closeConfirm}
    >
      <div
        role="dialog"
        aria-modal="true"
        className="lg-chrome animate-modal-pop w-full max-w-[370px] rounded-[28px] p-6 flex flex-col items-center text-center gap-4"
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className={`w-12 h-12 rounded-2xl flex items-center justify-center ${
            confirm.destructive ? "lg-tint-rose text-rose-200" : "lg-card text-indigo-200"
          }`}
        >
          <AlertTriangle className="w-6 h-6" />
        </div>

        <div className="flex flex-col gap-1.5">
          <h2 className="text-[16px] font-semibold tracking-tight text-white">{confirm.title}</h2>
          <p className="text-[13px] text-white/68 leading-relaxed">{confirm.message}</p>
        </div>

        <div className="grid grid-cols-2 gap-2.5 w-full pt-1">
          <button
            type="button"
            onClick={closeConfirm}
            className="lg-btn h-10 rounded-full text-[13px] font-medium"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={() => {
              closeConfirm();
              confirm.onConfirm();
            }}
            className={`h-10 rounded-full text-[13px] font-semibold ${
              confirm.destructive ? "lg-btn-danger" : "lg-btn-accent"
            }`}
          >
            {confirm.confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
};
