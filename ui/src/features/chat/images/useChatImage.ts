import { useEffect, useReducer } from "react";
import type { Api } from "../../../ipc/api";
import { useApi } from "../../../ipc/context";
import { describeError } from "../../../ipc/errorText";

export type ChatImageState = "loading" | "ready" | "missing" | "refused";
type Entry = { url?: string; bytes: number; state: ChatImageState; pins: number; listeners: Set<() => void> };

/**
 * S-IMG-3: pictures as `blob:` URLs, at most `maxEntries` or `maxBytes`; the oldest not on screen (pinned) go first and
 * their URL is revoked. Entries stay after their tile unmounts, so scrolling back does not ask the core again.
 */
export class ImageCache {
  private entries = new Map<string, Entry>(); // insertion order = least recently used first

  constructor(private maxEntries = 64, private maxBytes = 96 * 1024 * 1024) {}

  /** The entry for `key`, made (and loaded) when absent, and marked as just used. */
  use(key: string, load: () => Promise<{ mime: string; data: string; size: number }>): Entry {
    let entry = this.entries.get(key);
    if (entry) {
      this.entries.delete(key);
    } else {
      const made: Entry = { bytes: 0, state: "loading", pins: 0, listeners: new Set() };
      entry = made;
      load().then(image => {
        if (this.entries.get(key) !== made) return;
        const bytes = Uint8Array.from(atob(image.data), c => c.charCodeAt(0));
        made.url = URL.createObjectURL(new Blob([bytes], { type: image.mime }));
        made.bytes = image.size;
        made.state = "ready";
        this.evict();
        made.listeners.forEach(f => f());
      }, error => {
        made.state = describeError(error).code === "image_missing" ? "missing" : "refused";
        made.listeners.forEach(f => f());
      });
    }
    this.entries.set(key, entry);
    this.evict();
    return entry;
  }

  get(key: string): Entry | undefined {
    return this.entries.get(key);
  }

  get size(): number {
    return this.entries.size;
  }

  evict(): void {
    let bytes = 0;
    for (const entry of this.entries.values()) bytes += entry.bytes;
    for (const [key, entry] of this.entries) {
      if (this.entries.size <= this.maxEntries && bytes <= this.maxBytes) return;
      if (entry.pins > 0) continue;
      if (entry.url) URL.revokeObjectURL(entry.url);
      bytes -= entry.bytes;
      this.entries.delete(key);
    }
  }
}

export const imageCache = new ImageCache();

export const keyOf = (sessionId: string, path: string) => `${sessionId}\n${path}`;

function entryFor(api: Api, sessionId: string, path: string): Entry {
  return imageCache.use(keyOf(sessionId, path), () => api.chatImage(sessionId, path));
}

/** A chat picture through the core's checks (S-IMG-3); `visible` pins it so the cache keeps it while it is on screen. */
export function useChatImage(sessionId: string, path: string, visible: boolean): { url?: string; state: ChatImageState; size?: number } {
  const api = useApi();
  const [, render] = useReducer((n: number) => n + 1, 0);
  useEffect(() => {
    if (!visible) return;
    const entry = entryFor(api, sessionId, path);
    entry.pins += 1;
    entry.listeners.add(render);
    if (entry.state !== "loading") render();
    return () => {
      entry.pins -= 1;
      entry.listeners.delete(render);
      imageCache.evict();
    };
  }, [api, sessionId, path, visible]);
  const entry = imageCache.get(keyOf(sessionId, path));
  return entry ? { url: entry.url, state: entry.state, size: entry.bytes } : { state: "loading" };
}
