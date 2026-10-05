import React from "react";
import { useAppStore } from "../store/useAppStore";

export const Sidebar: React.FC = () => {
  const { view, setView, mode, runCalibration } = useAppStore();

  const handleAudioEngineClick = (e: React.MouseEvent) => {
    e.preventDefault();
    if (mode === "host") {
      setView("host");
    } else if (mode === "client") {
      setView("client");
    } else {
      setView("idle");
    }
  };

  const handleMatrixClick = (e: React.MouseEvent) => {
    e.preventDefault();
    setView("matrix");
  };

  const handleTelemetryClick = (e: React.MouseEvent) => {
    e.preventDefault();
    if (mode === "host") {
      setView("host");
    } else if (mode === "client") {
      setView("client");
    } else {
      setView("idle");
    }
  };

  const handleCalibratorClick = (e: React.MouseEvent) => {
    e.preventDefault();
    runCalibration();
  };

  const isEngineActive = view === "idle" || view === "host" || view === "client";
  const isMatrixActive = view === "matrix";

  return (
    <aside className="fixed left-0 top-20 bottom-8 w-64 bg-[#f4f4ef] border-r-2 border-[#1a1c19] z-40 flex flex-col justify-between p-4 select-none">
      <div className="flex flex-col gap-4">
        {/* Hardware Rack Header */}
        <div className="border-b-2 border-[#1a1c19] pb-2">
          <span className="font-label-sm text-xs uppercase font-bold text-[#1a1c19]">
            HARDWARE RACK
          </span>
        </div>

        {/* Rack Navigation */}
        <nav className="flex flex-col gap-2">
          <a
            href="#engine"
            onClick={handleAudioEngineClick}
            className={`px-3 py-2 font-label-md text-xs uppercase tracking-wider font-bold transition-all ${
              isEngineActive
                ? "bg-[#e8ff4a] text-[#191e00] border-2 border-[#1a1c19] shadow-[2px_2px_0_#1a1c19]"
                : "border-2 border-transparent text-[#464834] hover:border-[#1a1c19] hover:text-[#1a1c19]"
            }`}
          >
            AUDIO ENGINE
          </a>

          <a
            href="#matrix"
            onClick={handleMatrixClick}
            className={`px-3 py-2 font-label-md text-xs uppercase tracking-wider font-bold transition-all ${
              isMatrixActive
                ? "bg-[#e8ff4a] text-[#191e00] border-2 border-[#1a1c19] shadow-[2px_2px_0_#1a1c19]"
                : "border-2 border-transparent text-[#464834] hover:border-[#1a1c19] hover:text-[#1a1c19]"
            }`}
          >
            ROUTING MATRIX
          </a>

          <a
            href="#telemetry"
            onClick={handleTelemetryClick}
            className="px-3 py-2 border-2 border-transparent font-label-md text-xs uppercase tracking-wider text-[#464834] hover:border-[#1a1c19] hover:text-[#1a1c19] transition-all"
          >
            NET TELEMETRY
          </a>

          <button
            type="button"
            onClick={handleCalibratorClick}
            className="text-left px-3 py-2 border-2 border-transparent font-label-md text-xs uppercase tracking-wider text-[#464834] hover:border-[#1a1c19] hover:text-[#1a1c19] transition-all"
          >
            DSP CALIBRATOR
          </button>
        </nav>
      </div>

      {/* Master Clock Box */}
      <div className="border-2 border-[#1a1c19] bg-[#fafaf5] p-3 shadow-[2px_2px_0_#1a1c19]">
        <div className="flex justify-between items-center mb-1">
          <span className="font-label-sm text-xs uppercase font-bold text-[#1a1c19]">
            MASTER CLOCK
          </span>
          <span className="font-label-sm text-xs text-[#596400] font-bold">LOCKED</span>
        </div>
        <div className="font-label-lg text-sm font-bold text-[#1a1c19] font-mono">
          48.0000 kHz
        </div>
        <div className="font-label-sm text-[10px] text-[#464834] font-mono mt-0.5">
          DRIFT: ±0.02 μs
        </div>
      </div>
    </aside>
  );
};
