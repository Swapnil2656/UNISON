import React, { useState } from "react";
import { useAppStore } from "../store/useAppStore";
import * as api from "../lib/tauri";
import { Activity, FileAudio } from "lucide-react";

export const IdleModeSelector: React.FC = () => {
  const {
    selectedFile,
    pickFile,
    isAuditioning,
    auditionToggle,
    startHosting,
    targetAddress,
    setTargetAddress,
    connectClient,
    discoveredHosts,
  } = useAppStore();

  const [copiedIp, setCopiedIp] = useState(false);

  const handleCopyIp = async () => {
    await api.copyToClipboard(targetAddress);
    setCopiedIp(true);
    setTimeout(() => setCopiedIp(false), 1500);
  };

  const handleDrop = async (e: React.DragEvent) => {
    e.preventDefault();
    if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
      const file = e.dataTransfer.files[0];
      if (file.name.toLowerCase().endsWith(".wav")) {
        // If web File object has path property (Electron/Tauri)
        const path = (file as unknown as { path?: string }).path || `/tmp/${file.name}`;
        try {
          const info = await api.getAudioFileInfo(path);
          useAppStore.setState({ selectedFile: info });
        } catch {
          // fallback
          useAppStore.setState({
            selectedFile: {
              name: file.name,
              file_path: path,
              duration_ms: 300000,
              sample_rate: 48000,
              channels: 2,
              bit_depth: 24,
              file_size_bytes: file.size,
            },
          });
        }
      }
    }
  };

  return (
    <div className="p-6 flex flex-col gap-6 bg-[#fafaf5] select-none">
      {/* HERO BLACK INK BAND */}
      <section className="relative bg-[#1a1c19] text-[#fafaf5] p-6 md:p-8 overflow-hidden shadow-[4px_4px_0_#1a1c19]">
        {/* Halftone Dot Matrix Pattern */}
        <div className="absolute right-0 top-0 bottom-0 w-1/3 opacity-20 pointer-events-none select-none">
          <svg className="w-full h-full" xmlns="http://www.w3.org/2000/svg">
            <defs>
              <pattern id="dot-matrix-hero" x="0" y="0" width="12" height="12" patternUnits="userSpaceOnUse">
                <circle cx="2" cy="2" r="1.5" fill="#fafaf5" />
              </pattern>
            </defs>
            <rect width="100%" height="100%" fill="url(#dot-matrix-hero)" />
          </svg>
        </div>

        <div className="relative z-10 flex flex-col justify-between min-h-[140px] gap-4">
          <div className="flex items-center justify-between border-b border-[#fafaf5]/20 pb-2">
            <span className="font-label-sm text-xs uppercase tracking-widest text-[#e8ff4a]">
              TURN EVERY LAPTOP ON YOUR WI-FI INTO ONE SPEAKER SYSTEM
            </span>
            <div className="flex items-center gap-2 bg-[#fafaf5]/10 px-2 py-0.5 border border-[#fafaf5]/30">
              <span className="w-1.5 h-1.5 bg-[#e8ff4a] inline-block animate-neo-pulse"></span>
              <span className="font-label-sm text-xs font-mono text-[#fafaf5]">CORE: IDLE / READY</span>
            </div>
          </div>

          <div className="flex flex-col md:flex-row md:items-end justify-between gap-4">
            <h1 className="font-headline-xl text-3xl md:text-5xl uppercase text-[#fafaf5] tracking-tighter leading-none m-0">
              SYNC THE ROOM.
            </h1>
            <div className="bg-[#e8ff4a] text-[#191e00] p-3 border border-[#1a1c19] shadow-[2px_2px_0_#000] flex flex-col gap-0.5 self-start md:self-auto">
              <span className="font-label-sm text-xs font-bold tracking-tight">PRECISION AUDIO GRID</span>
              <span className="font-label-sm text-xs font-mono opacity-80">LATENCY PROFILE: &lt; 0.8ms</span>
            </div>
          </div>
        </div>
      </section>

      {/* MAIN DUAL-STATION WORKSPACE */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 items-stretch">
        {/* STATION CARD 1: HOST TRANSMITTER */}
        <div className="relative bg-[#ffffff] border-2 border-[#1a1c19] p-6 flex flex-col justify-between shadow-[4px_4px_0_#1a1c19] lg:-rotate-1 hover:rotate-0 transition-transform duration-200">
          <div className="flex flex-col gap-4">
            {/* Card Header Strip */}
            <div className="flex items-center justify-between border-b-2 border-[#1a1c19] pb-2">
              <div className="flex items-center gap-2 bg-[#1a1c19] text-[#fafaf5] px-2 py-1 font-label-md text-xs uppercase font-bold">
                <span>NODE 01 // AUDIO EMITTER</span>
              </div>
              <span className="font-label-sm text-xs text-[#464834] font-mono">STATUS: STANDBY</span>
            </div>

            {/* Dropzone Container */}
            <div
              onClick={pickFile}
              onDragOver={(e) => e.preventDefault()}
              onDrop={handleDrop}
              className="border-2 border-dashed border-[#1a1c19] bg-[#f4f4ef] hover:bg-[#eeeee9] p-6 flex flex-col items-center justify-center text-center cursor-pointer transition-colors relative group"
            >
              <div className="w-12 h-12 bg-[#1a1c19] text-[#e8ff4a] flex items-center justify-center mb-3 shadow-[2px_2px_0_#1a1c19] group-hover:scale-105 transition-transform">
                <Activity className="w-6 h-6 text-[#e8ff4a]" />
              </div>
              <span className="font-headline-sm text-sm uppercase text-[#1a1c19] mb-2 tracking-tight font-bold">
                DROP MASTER WAV FILE OR CLICK TO BROWSE
              </span>
              <div className="inline-flex items-center gap-2 bg-[#e3e3de] px-2 py-0.5 border border-[#1a1c19] font-label-sm text-xs text-[#1a1c19] mb-2">
                <span className="w-1.5 h-1.5 bg-[#596400] rounded-full"></span>
                <span>48,000 HZ · 32-BIT FLOAT · UNCOMPRESSED PCM</span>
              </div>

              {/* Simulated Waveform Inside Dropzone */}
              <div className="w-full flex items-end justify-center gap-1 h-8 opacity-40 mt-1">
                <span className="w-1 bg-[#1a1c19] h-2 animate-pulse"></span>
                <span className="w-1 bg-[#1a1c19] h-5"></span>
                <span className="w-1 bg-[#1a1c19] h-3"></span>
                <span className="w-1 bg-[#1a1c19] h-7 animate-pulse"></span>
                <span className="w-1 bg-[#1a1c19] h-4"></span>
                <span className="w-1 bg-[#1a1c19] h-6"></span>
                <span className="w-1 bg-[#1a1c19] h-2"></span>
                <span className="w-1 bg-[#1a1c19] h-8"></span>
                <span className="w-1 bg-[#1a1c19] h-4"></span>
                <span className="w-1 bg-[#1a1c19] h-3 animate-pulse"></span>
              </div>
            </div>

            {/* Selected File Spec Display */}
            {selectedFile && (
              <div className="bg-[#e8e8e3] border-2 border-[#1a1c19] p-3 flex items-center justify-between shadow-[2px_2px_0_#1a1c19]">
                <div className="flex items-center gap-2 overflow-hidden">
                  <FileAudio className="w-4 h-4 text-[#1a1c19] flex-shrink-0" />
                  <span className="font-label-sm text-xs font-mono truncate text-[#1a1c19] font-bold">
                    {selectedFile.name} ({(selectedFile.file_size_bytes / (1024 * 1024)).toFixed(1)} MB)
                  </span>
                </div>
                <button
                  type="button"
                  onClick={auditionToggle}
                  className={`px-3 py-1 border border-[#1a1c19] font-label-sm text-xs font-bold uppercase transition-all shadow-[1px_1px_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 ${
                    isAuditioning ? "bg-[#e8ff4a] text-[#191e00]" : "bg-[#fafaf5] text-[#1a1c19] hover:bg-[#e8ff4a]"
                  }`}
                >
                  {isAuditioning ? "STOP" : "AUDITION"}
                </button>
              </div>
            )}
          </div>

          {/* Split CTA Mechanical Button */}
          <div className="mt-6 flex">
            <button
              type="button"
              onClick={startHosting}
              className="flex-1 bg-[#e8ff4a] text-[#191e00] border-2 border-r-0 border-[#1a1c19] py-3 px-4 font-headline-sm text-sm uppercase tracking-wider font-bold shadow-[4px_4px_0_#1a1c19] hover:bg-[#d8ee3a] transition-all active:translate-x-1 active:translate-y-1 active:shadow-none"
            >
              [ INITIATE HOST STREAM
            </button>
            <button
              aria-label="Quick launch settings"
              type="button"
              onClick={startHosting}
              className="w-14 bg-[#ffffff] text-[#1a1c19] border-2 border-[#1a1c19] flex items-center justify-center font-headline-sm text-sm shadow-[4px_4px_0_#1a1c19] hover:bg-[#1a1c19] hover:text-[#fafaf5] transition-all active:translate-x-1 active:translate-y-1 active:shadow-none font-bold"
            >
              ↗ ]
            </button>
          </div>
        </div>

        {/* STATION CARD 2: CLIENT RECEIVER */}
        <div className="relative bg-[#e8ff4a] text-[#191e00] border-2 border-[#1a1c19] p-6 flex flex-col justify-between shadow-[4px_4px_0_#1a1c19] lg:rotate-1 hover:rotate-0 transition-transform duration-200">
          <div className="flex flex-col gap-4">
            {/* Card Header Strip */}
            <div className="flex items-center justify-between border-b-2 border-[#1a1c19] pb-2">
              <div className="flex items-center gap-2 bg-[#1a1c19] text-[#e8ff4a] px-2 py-1 font-label-md text-xs uppercase font-bold">
                <span>NODE 02 // SPEAKER CLIENT</span>
              </div>
              <span className="font-label-sm text-xs text-[#424b00] font-mono font-bold">RX READY</span>
            </div>

            {/* Target Address Input */}
            <div className="flex flex-col gap-1">
              <label className="font-label-sm text-xs uppercase font-bold tracking-wider text-[#191e00]" htmlFor="target-ip-input">
                TARGET IP & PORT (MANUAL OVERRIDE):
              </label>
              <div className="relative flex">
                <input
                  id="target-ip-input"
                  type="text"
                  value={targetAddress}
                  onChange={(e) => setTargetAddress(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && connectClient()}
                  className="w-full bg-[#fafaf5] text-[#1a1c19] border-[3px] border-[#1a1c19] py-2.5 px-3 font-label-lg text-sm font-mono focus:outline-none focus:bg-[#ffffff] selection:bg-[#e8ff4a] selection:text-[#191e00] font-bold"
                />
                <button
                  type="button"
                  onClick={handleCopyIp}
                  className="absolute right-2 top-2 bottom-2 px-2 bg-[#e8e8e3] border border-[#1a1c19] font-label-sm text-xs font-bold uppercase hover:bg-[#1a1c19] hover:text-[#fafaf5] transition-colors"
                >
                  {copiedIp ? "COPIED" : "COPY"}
                </button>
              </div>
            </div>

            {/* Connect CTA Button */}
            <button
              type="button"
              onClick={() => connectClient()}
              className="w-full bg-[#1a1c19] text-[#e8ff4a] border-2 border-[#1a1c19] py-3 px-4 font-headline-sm text-sm uppercase tracking-wider font-bold shadow-[4px_4px_0_#1a1c19] hover:bg-[#ffffff] hover:text-[#1a1c19] transition-all active:translate-x-1 active:translate-y-1 active:shadow-none"
            >
              [ CONNECT AS SPEAKER ↗ ]
            </button>

            {/* LAN Radar & Discovery List */}
            <div className="flex flex-col gap-2 mt-1">
              <div className="flex items-center justify-between pb-1 border-b border-[#1a1c19]/40">
                <span className="font-label-sm text-xs uppercase font-bold tracking-widest text-[#191e00]">
                  LAN RADAR (mDNS AUTO-DISCOVERY)
                </span>
                <span className="font-label-sm text-[10px] font-mono bg-[#1a1c19] text-[#fafaf5] px-1.5 py-0.5">
                  {discoveredHosts.length} ACTIVE NODES
                </span>
              </div>

              <div className="flex flex-col gap-2 max-h-44 overflow-y-auto">
                {discoveredHosts.map((host, idx) => (
                  <div
                    key={idx}
                    className="flex items-center justify-between bg-[#fafaf5] border border-[#1a1c19] p-2 shadow-[2px_2px_0_#1a1c19]"
                  >
                    <div className="flex flex-col min-w-0">
                      <span className="font-label-md text-xs font-bold uppercase text-[#1a1c19] truncate">
                        {host.name}
                      </span>
                      <span className="font-label-sm text-[10px] font-mono text-[#777962]">
                        {host.channel_info}
                      </span>
                    </div>
                    <div className="flex items-center gap-2">
                      <span className="font-label-sm text-[10px] font-mono bg-[#eeeee9] px-1.5 py-0.5 border border-[#1a1c19] text-[#1a1c19]">
                        {host.rtt_ms} MS
                      </span>
                      <button
                        type="button"
                        onClick={() => connectClient(`${host.address}:${host.port}`)}
                        className="px-2.5 py-1 bg-[#e8ff4a] border border-[#1a1c19] font-label-sm text-xs font-bold text-[#191e00] hover:bg-[#1a1c19] hover:text-[#e8ff4a] active:translate-x-0.5 active:translate-y-0.5 transition-all shadow-[1px_1px_0_#1a1c19]"
                      >
                        [ SYNC ↗ ]
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* HARDWARE DIAGNOSTICS & SYSTEM TELEMETRY STRIP */}
      <div className="bg-[#e8e8e3] border-2 border-[#1a1c19] p-3 shadow-[4px_4px_0_#1a1c19] flex flex-col md:flex-row items-start md:items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-3 font-label-sm text-xs font-mono text-[#1a1c19]">
          <span className="bg-[#1a1c19] text-[#fafaf5] px-1.5 py-0.5 font-bold">SYS.INFO</span>
          <span>TAURI v2 ACTIVE</span>
          <span className="text-[#777962]">/</span>
          <span>TCP 9875 HIGH-PRECISION STREAM</span>
          <span className="text-[#777962]">/</span>
          <span>ZERO CLOUD TELEMETRY</span>
          <span className="text-[#777962]">/</span>
          <span className="text-[#596400] font-bold">SUB-MS JITTER CORRECTION ACTIVE</span>
        </div>
        <div className="flex items-center gap-2 font-label-sm text-xs">
          <span className="text-[#464834] uppercase font-mono font-bold">SOCKET:</span>
          <span className="bg-[#fafaf5] border border-[#1a1c19] px-2 py-0.5 font-mono font-bold text-[#1a1c19]">
            TCP:9875
          </span>
        </div>
      </div>
    </div>
  );
};
