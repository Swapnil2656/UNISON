import React from "react";

export const MarqueeBanner: React.FC = () => {
  return (
    <div className="h-8 bg-[#e8ff4a] text-[#191e00] border-t-2 border-[#1a1c19] flex items-center overflow-hidden font-label-sm text-xs tracking-wider uppercase font-bold select-none">
      <div className="animate-marquee whitespace-nowrap flex items-center gap-4">
        <span className="flex items-center gap-4">
          <span>HOST</span>
          <span className="text-[10px]">✦</span>
          <span>CLIENT</span>
          <span className="text-[10px]">✦</span>
          <span>48 KHZ PCM</span>
          <span className="text-[10px]">✦</span>
          <span>SUB-MS SYNC</span>
          <span className="text-[10px]">✦</span>
          <span>LAN ONLY</span>
          <span className="text-[10px]">✦</span>
          <span>MULTICAST UDP</span>
          <span className="text-[10px]">✦</span>
          <span>JITTER BUFFER ZERO</span>
          <span className="text-[10px]">✦</span>
        </span>
        <span className="flex items-center gap-4">
          <span>HOST</span>
          <span className="text-[10px]">✦</span>
          <span>CLIENT</span>
          <span className="text-[10px]">✦</span>
          <span>48 KHZ PCM</span>
          <span className="text-[10px]">✦</span>
          <span>SUB-MS SYNC</span>
          <span className="text-[10px]">✦</span>
          <span>LAN ONLY</span>
          <span className="text-[10px]">✦</span>
          <span>MULTICAST UDP</span>
          <span className="text-[10px]">✦</span>
          <span>JITTER BUFFER ZERO</span>
          <span className="text-[10px]">✦</span>
        </span>
      </div>
    </div>
  );
};
