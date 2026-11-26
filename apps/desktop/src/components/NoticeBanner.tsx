import React from "react";
import { X } from "lucide-react";
import { useAppStore } from "../store/useAppStore";

export const NoticeBanner: React.FC = () => {
  const { notice, setNotice } = useAppStore();
  if (!notice) return null;
  const error = notice.kind === "error";
  return (
    <div
      role={error ? "alert" : "status"}
      className={`mx-6 mt-4 border-2 border-ink px-4 py-3 flex items-start justify-between gap-4 neo-shadow-sm ${
        error ? "bg-alert text-white" : "bg-ok-soft text-ink"
      }`}
    >
      <span className="font-body text-sm leading-snug selectable">{notice.text}</span>
      <button type="button" aria-label="Dismiss" onClick={() => setNotice(null)} className="shrink-0 mt-0.5">
        <X className="w-4 h-4" />
      </button>
    </div>
  );
};
