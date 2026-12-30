import React, { useState } from "react";
import { ArrowLeft, ArrowRight, Bluetooth, ListMusic, Radio, Users, Volume2, X } from "lucide-react";

interface Props {
  onClose: () => void;
}

const STEPS = [
  {
    badge: "Step 1 of 3",
    title: "Welcome to Unison",
    subtitle: "Turn any laptops into one big speaker system.",
    body: "Unison keeps music playing at the exact same moment on every computer in the room—no echo, no lag, and no complicated setup.",
    visual: (
      <div className="flex items-center justify-center gap-4 py-4">
        <div className="lg-card w-16 h-16 rounded-2xl flex items-center justify-center text-amber-300">
          <Radio className="w-7 h-7" />
        </div>
        <div className="flex items-center gap-1">
          <span className="w-1.5 h-1.5 rounded-full bg-amber-400 animate-pulse" />
          <span className="w-1.5 h-1.5 rounded-full bg-amber-400 animate-pulse" style={{ animationDelay: "0.15s" }} />
          <span className="w-1.5 h-1.5 rounded-full bg-amber-400 animate-pulse" style={{ animationDelay: "0.3s" }} />
        </div>
        <div className="lg-card w-16 h-16 rounded-2xl flex items-center justify-center text-emerald-200">
          <Volume2 className="w-7 h-7" />
        </div>
        <div className="lg-card w-16 h-16 rounded-2xl flex items-center justify-center text-emerald-200">
          <Volume2 className="w-7 h-7" />
        </div>
      </div>
    ),
  },
  {
    badge: "Step 2 of 3",
    title: "Share or Join in 2 clicks",
    subtitle: "One person shares sound. Everyone else types the 5-digit code.",
    body: "Works on home Wi-Fi, college Wi-Fi, or a phone hotspot. Just turn on “Different Wi-Fi or hotspot?” if you aren’t on the same network.",
    visual: (
      <div className="grid grid-cols-2 gap-3 py-3">
        <div className="lg-card rounded-2xl p-4 flex flex-col gap-1.5 text-left">
          <span className="text-[11px] font-semibold text-amber-300 uppercase tracking-wider">Host</span>
          <span className="text-[14px] font-semibold text-white">Share Sound</span>
          <span className="text-[11.5px] text-white/58 leading-snug">
            Click Start Sharing to get a simple 5-digit code (or QR code).
          </span>
        </div>
        <div className="lg-card rounded-2xl p-4 flex flex-col gap-1.5 text-left">
          <span className="text-[11px] font-semibold text-emerald-200 uppercase tracking-wider">Friends</span>
          <span className="text-[14px] font-semibold text-white">Join a Room</span>
          <span className="text-[11.5px] text-white/58 leading-snug">
            Type the 5-digit code to turn your computer into a speaker.
          </span>
        </div>
      </div>
    ),
  },
  {
    badge: "Step 3 of 3",
    title: "Play together",
    subtitle: "Works with Spotify, Apple Music, YouTube Music & more.",
    body: "Just hit play in your favorite music app. Switch output to a Bluetooth speaker anytime, or adjust each friend’s volume right from Unison.",
    visual: (
      <div className="grid grid-cols-3 gap-2.5 py-3">
        <div className="lg-card rounded-2xl p-3 flex flex-col items-center gap-1.5 text-center">
          <ListMusic className="w-5 h-5 text-amber-300" />
          <span className="text-[11.5px] font-medium text-white">Any Music App</span>
          <span className="text-[10.5px] text-white/50">Spotify, Apple, YT</span>
        </div>
        <div className="lg-card rounded-2xl p-3 flex flex-col items-center gap-1.5 text-center">
          <Bluetooth className="w-5 h-5 text-emerald-200" />
          <span className="text-[11.5px] font-medium text-white">Bluetooth</span>
          <span className="text-[10.5px] text-white/50">Switch in 1 click</span>
        </div>
        <div className="lg-card rounded-2xl p-3 flex flex-col items-center gap-1.5 text-center">
          <Users className="w-5 h-5 text-orange-300" />
          <span className="text-[11.5px] font-medium text-white">Room Volume</span>
          <span className="text-[10.5px] text-white/50">Per-speaker control</span>
        </div>
      </div>
    ),
  },
];

export const OnboardingModal: React.FC<Props> = ({ onClose }) => {
  const [step, setStep] = useState(0);
  const current = STEPS[step];
  const isLast = step === STEPS.length - 1;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/68 backdrop-blur-lg flex items-center justify-center p-4"
      onClick={onClose}
    >
      <div
        className="lg-panel rounded-[30px] p-7 w-full max-w-[500px] flex flex-col gap-5 animate-modal-pop"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between">
          <span className="lg-card px-2.5 py-0.5 rounded-full text-[11px] font-medium text-amber-200">
            {current.badge}
          </span>
          <button
            type="button"
            onClick={onClose}
            className="lg-btn h-8 px-3 rounded-full text-[11.5px] font-medium flex items-center gap-1 text-white/75"
          >
            Skip
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="flex flex-col gap-2 text-center">
          <h2 className="text-[26px] font-semibold tracking-tight text-white leading-tight">{current.title}</h2>
          <p className="text-[14px] font-medium text-white/82">{current.subtitle}</p>
        </div>

        <div>{current.visual}</div>

        <p className="text-[13px] text-white/60 text-center leading-relaxed max-w-[410px] mx-auto">
          {current.body}
        </p>

        {/* Step Dots */}
        <div className="flex items-center justify-center gap-2 pt-1">
          {STEPS.map((_, i) => (
            <button
              key={i}
              type="button"
              aria-label={`Go to step ${i + 1}`}
              onClick={() => setStep(i)}
              className={`h-1.5 rounded-full transition-all duration-200 ${
                i === step ? "w-6 bg-white" : "w-1.5 bg-white/25 hover:bg-white/45"
              }`}
            />
          ))}
        </div>

        <div className="flex items-center justify-between gap-3 pt-1">
          <button
            type="button"
            onClick={() => setStep((s) => Math.max(0, s - 1))}
            disabled={step === 0}
            className="lg-btn h-10 px-4 rounded-full text-[12.5px] font-medium flex items-center gap-1.5"
          >
            <ArrowLeft className="w-3.5 h-3.5" />
            Back
          </button>

          <button
            type="button"
            onClick={() => (isLast ? onClose() : setStep((s) => s + 1))}
            className="lg-btn-accent h-10 px-6 rounded-full text-[13px] font-semibold flex items-center gap-1.5"
          >
            {isLast ? "Get Started" : "Next"}
            {!isLast && <ArrowRight className="w-3.5 h-3.5" />}
          </button>
        </div>
      </div>
    </div>
  );
};
