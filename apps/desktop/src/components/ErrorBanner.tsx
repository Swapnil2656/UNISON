import React from "react";
import { useAppStore } from "../store/useAppStore";
import { X } from "lucide-react";

export const ErrorBanner: React.FC = () => {
  const { errorBanner, setError } = useAppStore();

  if (!errorBanner) return null;

  return (
    <div className="w-full bg-[#ba1a1a] text-white px-4 py-2 border-b-2 border-[#1a1c19] flex items-center justify-between shadow-[2px_2px_0_#1a1c19] z-30 sticky top-0">
      <div className="flex items-center gap-2 font-label-sm text-xs uppercase font-bold tracking-wide">
        <span className="w-2 h-2 bg-white inline-block animate-neo-pulse"></span>
        <span>ERROR :: {errorBanner}</span>
      </div>
      <button
        type="button"
        onClick={() => setError(null)}
        className="w-5 h-5 bg-white/20 hover:bg-white text-white hover:text-[#ba1a1a] flex items-center justify-center transition-colors"
      >
        <X className="w-3.5 h-3.5" />
      </button>
    </div>
  );
};
