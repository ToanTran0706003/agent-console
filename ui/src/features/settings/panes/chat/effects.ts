import { useLayoutEffect, type RefObject } from "react";
import type { ChatWidth } from "../../../../bindings/ChatWidth";
import { SETTINGS_BLOCK_DEFAULTS } from "../../../../ipc/seed";
import { useSettings } from "../../../../state/settings";

const widths: Record<ChatWidth, string> = { comfortable: "var(--chat-max)", wide: "64rem", full: "100%" };

/** Scope appearance to this chat. The settings effects registry also calls this without a chat root. */
export default function useChatAppearance(root?: RefObject<HTMLElement | null>, sessionId?: string) {
  const chat = useSettings(s => s.settings?.chat) ?? SETTINGS_BLOCK_DEFAULTS.chat;
  useLayoutEffect(() => {
    const node = root?.current;
    if (!node) return;
    node.style.setProperty("--chat-contrast", String(chat.contrast / 100));
    node.style.setProperty("--chat-font", chat.font_family || "var(--font-sans)");
    node.style.setProperty("--chat-size", `${chat.font_size}px`);
    node.style.setProperty("--chat-code-size", `${chat.code_font_size}px`);
    node.style.setProperty("--chat-width", widths[chat.width]);
  }, [root, sessionId, chat]);
}
