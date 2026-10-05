import React from "react";
import { useAppStore } from "../store/useAppStore";
import { AlertTriangle } from "lucide-react";

export const ConfirmModal: React.FC = () => {
  const { confirmDialog, hideConfirm } = useAppStore();

  if (!confirmDialog) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
      <div className="w-full max-w-md bg-[#fafaf5] border-2 border-[#1a1c19] shadow-[6px_6px_0_#1a1c19] p-6 flex flex-col gap-4">
        <div className="flex items-center gap-3 border-b-2 border-[#1a1c19] pb-3">
          <div className="w-8 h-8 bg-[#ba1a1a] text-white flex items-center justify-center font-bold">
            <AlertTriangle className="w-5 h-5 text-white" />
          </div>
          <h2 className="font-headline-sm text-base uppercase text-[#1a1c19] font-bold tracking-tight">
            {confirmDialog.title}
          </h2>
        </div>

        <p className="font-body-md text-sm text-[#464834]">
          {confirmDialog.message}
        </p>

        <div className="flex justify-end gap-3 pt-2">
          <button
            type="button"
            onClick={hideConfirm}
            className="px-4 py-2 bg-[#eeeee9] text-[#1a1c19] border-2 border-[#1a1c19] font-label-md text-xs font-bold uppercase shadow-[2px_2px_0_#1a1c19] hover:bg-[#e8e8e3] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all"
          >
            CANCEL
          </button>
          <button
            type="button"
            onClick={() => {
              hideConfirm();
              confirmDialog.onConfirm();
            }}
            className="px-4 py-2 bg-[#ba1a1a] text-white border-2 border-[#1a1c19] font-label-md text-xs font-bold uppercase shadow-[2px_2px_0_#1a1c19] hover:bg-[#93000a] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all"
          >
            {confirmDialog.confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
};
