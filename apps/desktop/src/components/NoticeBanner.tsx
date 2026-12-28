import React from "react";
import { AlertCircle, CheckCircle2, X } from "lucide-react";
import { useAppStore } from "../store/useAppStore";

export const NoticeBanner: React.FC = () => {
  const { notice, setNotice } = useAppStore();
  if (!notice) return null;
  const error = notice.kind === "error";

  return (
    <div className="max-w-[1040px] mx-auto px-6 pt-3 animate-view-in">
      <div
        role={error ? "alert" : "status"}
        className={`rounded-2xl px-4 py-3 flex items-start justify-between gap-3 ${
          error ? "lg-tint-rose text-rose-50" : "lg-tint-emerald text-emerald-50"
        }`}
      >
        <div className="flex items-start gap-2.5 min-w-0">
          {error ? (
            <AlertCircle className="w-4 h-4 text-rose-300 shrink-0 mt-0.5" />
          ) : (
            <CheckCircle2 className="w-4 h-4 text-emerald-300 shrink-0 mt-0.5" />
          )}
          <span className="text-[13px] leading-relaxed selectable">{notice.text}</span>
        </div>
        <button
          type="button"
          aria-label="Dismiss"
          onClick={() => setNotice(null)}
          className="shrink-0 w-6 h-6 rounded-full flex items-center justify-center text-white/65 hover:text-white hover:bg-white/15 transition-colors"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};
