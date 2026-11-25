import { create } from "zustand";

/** The picture the image viewer (S-IMG-4) shows, if any. */
export const useImageViewer = create<{ open?: { sessionId: string; path: string }; show(sessionId: string, path: string): void; close(): void }>(set => ({
  show: (sessionId, path) => set({ open: { sessionId, path } }),
  close: () => set({ open: undefined }),
}));
