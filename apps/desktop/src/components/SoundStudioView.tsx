import React from "react";
import { DjModeView, SpectrumAnalyzer } from "./DjModeView";
import { PrecisionAudioMatrix } from "./PrecisionAudioMatrix";

export type SoundTab = "speakers" | "dj";

interface Props {
  initialTab?: SoundTab;
}

/**
 * Single unified "SOUND" section combining the Sound Deck, Vertical EQ Mixer,
 * Connected Speakers Matrix, and bottom Spectrum Analyzer on one continuous page.
 */
export const SoundStudioView: React.FC<Props> = () => (
  <div className="w-full flex-1 flex flex-col bg-transparent pt-12">
    <DjModeView embedded hideSpectrum />
    <PrecisionAudioMatrix embedded />
    <div className="mt-auto">
      <SpectrumAnalyzer />
    </div>
  </div>
);
