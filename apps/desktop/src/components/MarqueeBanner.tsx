import React from "react";
import { useAppStore } from "../store/useAppStore";

/** A ticker of what is true right now */
export const MarqueeBanner: React.FC = () => {
  const { status, appInfo, localAddresses } = useAppStore();
  const host = status?.host;
  const client = status?.client;

  const items: string[] = [];
  if (host) {
    items.push(`SESSION ${host.code}`);
    items.push(`${host.speakers.length} SPEAKER${host.speakers.length === 1 ? "" : "S"} JOINED`);
    items.push(host.source_kind === "file" ? `FILE ${host.input_device.toUpperCase()}` : "SHARING THIS COMPUTER'S SOUND");
    if (host.relay.state === "active") items.push("ALSO REACHABLE OVER THE INTERNET");
  } else if (client) {
    items.push(`PLAYING ${client.host_name.toUpperCase()}`);
    items.push(client.ready ? "IN SYNC" : "MATCHING CLOCKS");
    items.push(`ROUND TRIP ${client.rtt_ms.toFixed(1)} MS`);
  } else {
    items.push("HOST OR JOIN A SESSION");
    items.push("JOIN WITH A FIVE-DIGIT CODE");
  }
  items.push("48 KHZ STEREO");
  items.push("500 MS PLAYOUT BUFFER");
  items.push(`PROTOCOL v${appInfo?.protocol_version ?? "—"}`);
  if (localAddresses[0]) items.push(`THIS COMPUTER ${localAddresses[0]}`);
  items.push("NEVER RECORDS THE MICROPHONE");

  const row = (
    <span className="flex items-center gap-4 pr-4 whitespace-nowrap">
      {items.map((item, i) => (
        <React.Fragment key={i}>
          <span className="whitespace-nowrap">{item}</span>
          <span className="text-[10px]">✦</span>
        </React.Fragment>
      ))}
    </span>
  );

  return (
    <div className="h-7 bg-acid text-acid-ink border-y-2 border-ink overflow-hidden flex items-center font-mono text-[11px] font-bold tracking-wider">
      <div className="animate-marquee">
        {row}
        {row}
      </div>
    </div>
  );
};
