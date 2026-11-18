import { create } from "zustand";

/** Unsaved slider drafts take precedence over replies to older saves. Only useBackground writes CSS. */
export const useBackgroundPreview = create<{ dim: number | null; panel: number | null }>()(() => ({
  dim: null,
  panel: null,
}));
