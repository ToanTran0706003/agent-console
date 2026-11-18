import { describe, expect, it } from "vitest";
import { DEFAULT_PLAYBACK_STATE, shouldPlay, type PlaybackState } from "./playback";

// S-BG-6
describe("background playback", () => {
  const combinations = Array.from({ length: 128 }, (_, mask) => {
    const state: PlaybackState = {
      animated: Boolean(mask & 1),
      paused: Boolean(mask & 2),
      reducedMotion: Boolean(mask & 4),
      documentHidden: Boolean(mask & 8),
      windowVisible: Boolean(mask & 16),
      pauseInactive: Boolean(mask & 32),
      windowActive: Boolean(mask & 64),
    };
    const blockers = [
      !state.animated, state.paused, state.reducedMotion, state.documentHidden,
      !state.windowVisible, state.pauseInactive && !state.windowActive,
    ];
    return { ...state, expected: !blockers.includes(true) };
  });

  it.each(combinations)("evaluates $animated/$paused/$reducedMotion/$documentHidden/$windowVisible/$pauseInactive/$windowActive", ({ expected, ...state }) => {
    expect(shouldPlay(state)).toBe(expected);
  });

  it("defaults to pause when inactive and initially visible", () => {
    expect(DEFAULT_PLAYBACK_STATE).toEqual({
      animated: false, paused: false, reducedMotion: false, documentHidden: false,
      windowVisible: true, pauseInactive: true, windowActive: true,
    });
    expect(shouldPlay(DEFAULT_PLAYBACK_STATE)).toBe(false);
    expect(shouldPlay({ ...DEFAULT_PLAYBACK_STATE, animated: true, windowActive: false })).toBe(false);
  });
});
