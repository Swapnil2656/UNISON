/** Imperative control bridge between PlayerBar and YouTubePlayerHost. */
export interface YtController {
  togglePlayPause: () => void;
  seekMs: (ms: number) => void;
  stop: () => void;
}

let activeController: YtController | null = null;

export const registerYtController = (controller: YtController | null) => {
  activeController = controller;
};

export const ytControl = {
  togglePlayPause: () => activeController?.togglePlayPause(),
  seekMs: (ms: number) => activeController?.seekMs(ms),
  stop: () => activeController?.stop(),
};
