import React, { useEffect, useRef, useState } from "react";
import { Bluetooth, Check, ChevronDown } from "lucide-react";

export interface GlassSelectOption {
  value: string;
  label: string;
  badge?: string;
  isBluetooth?: boolean;
}

interface Props {
  id?: string;
  value: string;
  options: GlassSelectOption[];
  placeholder?: string;
  onChange: (value: string) => void;
  className?: string;
}

/**
 * Custom Liquid Glass dropdown that avoids macOS WebKit's blank-paint bug on
 * blurred native <select> elements and always renders crisp readable labels.
 */
export const GlassSelect: React.FC<Props> = ({
  id,
  value,
  options,
  placeholder = "Select a speaker…",
  onChange,
  className = "",
}) => {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onOutside = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onOutside);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onOutside);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const selected = options.find((o) => o.value === value) ?? options[0];
  const displayLabel = selected?.label || placeholder;

  return (
    <div ref={rootRef} className={`relative w-full ${className}`}>
      <button
        id={id}
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={`w-full h-10 px-3 flex items-center justify-between gap-2 text-left text-[12.5px] font-medium border transition-colors ${
          open
            ? "bg-[#0a0a0a] border-white"
            : "bg-[#000000] border-[#303030] hover:border-[#666666]"
        } text-white`}
      >
        <span className="flex items-center gap-2 min-w-0 truncate">
          {selected?.isBluetooth && <Bluetooth className="w-3.5 h-3.5 text-[#22e58b] shrink-0" />}
          <span className={selected ? "text-white truncate" : "text-white/45 truncate"}>
            {displayLabel}
          </span>
        </span>
        <ChevronDown
          className={`w-4 h-4 text-white/60 shrink-0 transition-transform duration-150 ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open && (
        <div
          role="listbox"
          className="absolute left-0 right-0 mt-[-1px] z-50 bg-[#000000] border border-[#404040] max-h-56 overflow-y-auto divide-y divide-[#1f1f1f]"
        >
          {options.length === 0 ? (
            <div className="px-3 py-2 text-[12px] text-white/45">No devices found</div>
          ) : (
            options.map((opt) => {
              const active = opt.value === (selected?.value ?? "");
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="option"
                  aria-selected={active}
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                  }}
                  className={`w-full px-3 py-2 flex items-center justify-between gap-2 text-left text-[12px] transition-colors ${
                    active
                      ? "bg-white text-black font-semibold"
                      : "text-white/85 hover:bg-[#141414]"
                  }`}
                >
                  <span className="flex items-center gap-2 min-w-0 truncate">
                    {opt.isBluetooth && <Bluetooth className="w-3.5 h-3.5 text-[#22e58b] shrink-0" />}
                    <span className="truncate">{opt.label}</span>
                    {opt.badge && (
                      <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-white/[0.09] text-white/65 shrink-0">
                        {opt.badge}
                      </span>
                    )}
                  </span>
                  {active && <Check className="w-3.5 h-3.5 text-[#22e58b] shrink-0" />}
                </button>
              );
            })
          )}
        </div>
      )}
    </div>
  );
};
