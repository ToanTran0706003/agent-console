export interface PlaybackState {
  animated: boolean;
  paused: boolean;
  reducedMotion: boolean;
  documentHidden: boolean;
  windowVisible: boolean;
  pauseInactive: boolean;
  windowActive: boolean;
}

export const DEFAULT_PLAYBACK_STATE: Readonly<PlaybackState> = {
  animated: false,
  paused: false,
  reducedMotion: false,
  documentHidden: false,
  windowVisible: true,
  pauseInactive: true,
  windowActive: true,
};

export function shouldPlay(state: Readonly<PlaybackState>): boolean {
  return state.animated && !state.paused && !state.reducedMotion &&
    !state.documentHidden && state.windowVisible &&
    (!state.pauseInactive || state.windowActive);
}
