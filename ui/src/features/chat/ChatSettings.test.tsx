import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { ChatSettings } from "../../bindings/ChatSettings";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { wireStores } from "../../state/wire";
import { SettingsEffects } from "../../next/settings/SettingsEffects";
import chatCss from "./chat.css?raw";
import composerCss from "./composer.css?raw";
import nextChatCss from "../../next/Chat.css?raw";
import tokensCss from "../../styles/tokens.css?raw";

it("comfortable_chat_width_is_560px", () => {
  expect(tokensCss).toMatch(/--chat-max:\s*35rem;/);
  expect(nextChatCss).not.toMatch(/--chat-max:\s*47\.5rem/);
  expect(nextChatCss).toContain("max-width: var(--chat-width, var(--chat-max))");
});
it("the transcript scrolls across the pane while rows use the reading width", () => {
  expect(nextChatCss).toMatch(/\.chat \.tr-list \{[^}]*width: 100%;[^}]*max-width: none;/);
  expect(nextChatCss).toMatch(/\.chat \.tr-list > \* \{[^}]*max-width: var\(--chat-width, var\(--chat-max\)\);/);
});
import { ChatView } from "../../next/ChatView";
import { Transcript } from "../../next/Transcript";

async function show(patch: Partial<ChatSettings> = {}) {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.settings.chat = { ...api.seed.settings.chat, ...patch };
  const view = renderWithApi(<><SettingsEffects /><ChatView sessionId="s-run" /></>, api);
  await act(async () => {
    await useSessions.getState().load(api);
    useSettings.getState().set(await api.settingsGet());
    useTranscript.getState().load("s-run", []);
  });
  return view;
}

// S-SE-7
describe("S-SE-7 Chat consumers", () => {
  async function showDivider(lastSeen: number | null = 2, enabled = true) {
    setLanguage("en");
    const api = new FakeApi();
    api.sessions.find(s => s.id === "s-run")!.last_seen_seq = lastSeen;
    api.seed.settings.chat.mark_new = enabled;
    api.seed.transcripts["s-run"] = [
      { seq: 2, at: "t", event: { type: "assistant_text", id: "seen", text: "seen reply" } },
      { seq: 4, at: "t", event: { type: "assistant_text", id: "unseen", text: "new reply" } },
      { seq: 7, at: "t", event: { type: "assistant_text", id: "later", text: "later reply" } },
    ];
    const view = renderWithApi(<ChatView />, api);
    const off = wireStores(api);
    await act(async () => {
      await useSessions.getState().load(api);
      useSettings.getState().set(await api.settingsGet());
      useUi.getState().openSession("s-run");
    });
    return { ...view, off };
  }

  it("draws one localized divider before the first unseen message and keeps the opening snapshot", async () => {
    const { api, off, unmount } = await showDivider();
    try {
      const divider = screen.getByRole("separator", { name: "New" });
      expect(screen.getAllByRole("separator", { name: "New" })).toHaveLength(1);
      expect(divider.previousElementSibling).toHaveTextContent("seen reply");
      expect(divider.nextElementSibling).toHaveTextContent("new reply");
      expect(useSessions.getState().byId["s-run"]).toMatchObject({ last_seen_seq: 7 });
      await act(async () => { await api.sessionMarkRead("s-run"); });
      expect(screen.getByRole("separator", { name: "New" })).toBe(divider);
      act(() => setLanguage("vi"));
      expect(screen.getByRole("separator", { name: "Mới" })).toHaveTextContent("Mới");
      await act(async () => { useUi.getState().openSession("s-wait"); });
      await act(async () => { useUi.getState().openSession("s-run"); });
      expect(screen.queryByRole("separator", { name: "Mới" })).toBeNull();
    } finally { unmount(); off(); }
  });

  it.each([[2, false], [7, true], [null, true]] as const)("shows no divider for last_seen_seq=%s and mark_new=%s", async (seen, enabled) => {
    const { off, unmount } = await showDivider(seen, enabled);
    try {
      expect(screen.getByText("new reply")).toBeInTheDocument();
      expect(screen.queryByRole("separator", { name: "New" })).toBeNull();
    } finally { unmount(); off(); }
  });

  it("draws no divider above what arrives while the chat is open", async () => {
    const { off, unmount } = await showDivider(7);
    try {
      act(() => useTranscript.getState().append("s-run", { seq: 8, at: "t", event: { type: "assistant_text", id: "live", text: "live reply" } }));
      expect(screen.getByText("live reply")).toBeInTheDocument();
      expect(screen.queryByRole("separator", { name: "New" })).toBeNull();
    } finally { unmount(); off(); }
  });

  it("places the divider inside a tool run that crosses the read boundary", async () => {
    const { off, unmount } = await showDivider();
    try {
      act(() => useTranscript.getState().load("s-run", [
        { seq: 2, at: "t", event: { type: "tool_started", id: "tool", name: "Bash", input: {} } },
        { seq: 4, at: "t", event: { type: "tool_finished", id: "tool", ok: true, output_preview: "done" } },
      ]));
      const divider = screen.getByRole("separator", { name: "New" });
      expect(divider.previousElementSibling?.firstElementChild).toHaveClass("transcript-tools");
      expect(divider.nextElementSibling?.firstElementChild).toHaveClass("transcript-tools");
    } finally { unmount(); off(); }
  });

  it("applies live CSS variables on the chat root and CSS consumes them with existing defaults", async () => {
    const { container } = await show();
    const root = container.querySelector<HTMLElement>(".chat")!;
    expect(root.style.getPropertyValue("--chat-contrast")).toBe("1");
    expect(root.style.getPropertyValue("--chat-font")).toBe("var(--font-sans)");
    expect(root.style.getPropertyValue("--chat-size")).toBe("14px");
    expect(root.style.getPropertyValue("--chat-code-size")).toBe("12px");
    expect(root.style.getPropertyValue("--chat-width")).toBe("var(--chat-max)");
    act(() => {
      const settings = useSettings.getState().settings!;
      useSettings.getState().set({ ...settings, chat: { ...settings.chat, contrast: 75, font_family: "Consolas", font_size: 18, code_font_size: 16, width: "wide" } });
    });
    expect(root.style.getPropertyValue("--chat-contrast")).toBe("0.75");
    expect(root.style.getPropertyValue("--chat-font")).toBe("Consolas");
    expect(root.style.getPropertyValue("--chat-size")).toBe("18px");
    expect(root.style.getPropertyValue("--chat-code-size")).toBe("16px");
    expect(root.style.getPropertyValue("--chat-width")).toBe("64rem");
    act(() => {
      const settings = useSettings.getState().settings!;
      useSettings.getState().set({ ...settings, chat: { ...settings.chat, width: "full" } });
    });
    expect(root.style.getPropertyValue("--chat-width")).toBe("100%");
    expect(chatCss).toContain("var(--chat-size, 14px)");
    expect(chatCss).toContain("var(--chat-code-size, 12px)");
    expect(chatCss).toContain("var(--chat-width, var(--chat-max))");
    expect(chatCss).toContain("var(--chat-contrast, 1)");
    expect(composerCss).toContain("var(--chat-font, var(--font-sans))");
    expect(composerCss).toContain("var(--chat-width, var(--chat-max))");
  });

  it("swaps Enter and Ctrl/Meta+Enter and the hint while retaining newline and IME guards", async () => {
    const { api, user } = await show({ enter_queues: false });
    const box = screen.getByRole("textbox", { name: /message/i });
    fireEvent.change(box, { target: { value: "IME" } });
    expect(screen.getByText("Enter steers · Ctrl+Enter queues · Esc stops")).toBeInTheDocument();
    fireEvent.keyDown(box, { key: "Enter", isComposing: true });
    expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
    await user.clear(box);
    await user.type(box, "a{Shift>}{Enter}{/Shift}b{Enter}");
    expect(api.calls).toContainEqual({ name: "sessionSend", args: ["s-run", "a\nb", [], true, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
    await user.type(box, "later{Control>}{Enter}{/Control}");
    expect(api.calls).toContainEqual({ name: "sessionSend", args: ["s-run", "later", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
    await user.type(box, "also later{Meta>}{Enter}{/Meta}");
    expect(api.calls).toContainEqual({ name: "sessionSend", args: ["s-run", "also later", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)] });
    act(() => setLanguage("vi"));
    fireEvent.change(box, { target: { value: "draft" } });
    expect(screen.getByText("Enter chen vào lượt · Ctrl+Enter xếp hàng · Esc để dừng")).toBeInTheDocument();
  });

  it.each([true, false])("sending while reading older messages scrolls only when scroll_on_send=%s", async enabled => {
    const { api, user, unmount } = await show({ scroll_on_send: enabled });
    const off = wireStores(api);
    try {
      const list = screen.getByTestId("transcript-list");
      Object.defineProperty(list, "scrollHeight", { configurable: true, value: 2000 });
      Object.defineProperty(list, "clientHeight", { configurable: true, value: 500 });
      list.scrollTop = 100;
      fireEvent.scroll(list);
      await user.type(screen.getByRole("textbox", { name: /message/i }), "send{Control>}{Enter}{/Control}");
      await waitFor(() => expect(list.scrollTop).toBe(enabled ? 1500 : 100));
      act(() => useTranscript.getState().delta("s-run", "reply", "reply text"));
      expect(list.scrollTop).toBe(enabled ? 1500 : 100);
      expect(screen.queryByRole("button", { name: /new messages?|Jump to latest/ }) !== null).toBe(!enabled);
    } finally { unmount(); off(); }
  });

  it("does not guess a New divider from unread when there is no last-seen sequence", async () => {
    await show({ mark_new: true });
    act(() => {
      const session = useSessions.getState().byId["s-run"]!;
      useSessions.getState().upsert({ ...session, unread: true });
      useTranscript.getState().load("s-run", [{ seq: 2, at: "t", event: { type: "assistant_text", id: "a", text: "unread reply" } }]);
    });
    expect(screen.getByText("unread reply")).toBeInTheDocument();
    expect(screen.queryByText(/^New$/)).toBeNull();
    expect(screen.queryByRole("separator", { name: "New" })).toBeNull();
  });

  it("rolls file changes into completed turns only, uses actual diff counts, and follows turn_diffs", async () => {
    setLanguage("en");
    const { container } = renderWithApi(<Transcript sessionId="s-run" />);
    const events: AgentEvent[] = [
      { type: "file_changed", id: "f", path: "a.ts", kind: "update", diff: "--- a/a.ts\n+++ b/a.ts\n@@ -1 +1,2 @@\n-old\n+new\n+++content" },
      { type: "file_changed", id: "g", path: "a.ts", kind: "update", diff: "@@ -1 +1 @@\n-next\n+last" },
      { type: "file_changed", id: "h", path: "b.ts", kind: "update", diff: null },
      { type: "assistant_text", id: "reply", text: "Done" },
      { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null },
      { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null },
      { type: "file_changed", id: "pending", path: "pending.ts", kind: "update", diff: "@@ -1 +1 @@\n-x\n+y" },
    ];
    const items: TranscriptItem[] = events.map((event, seq) => ({ seq, at: "t", event }));
    act(() => useTranscript.getState().load("s-run", items));
    const summary = screen.getByRole("region", { name: "Turn changes" });
    expect(within(summary).getAllByRole("listitem")).toHaveLength(2);
    expect(within(summary).getByText("a.ts").closest("li")).toHaveTextContent("+3 −2");
    expect(within(summary).getByText("b.ts").closest("li")).not.toHaveTextContent(/[+−]\d/);
    expect(within(summary).queryByText("pending.ts")).toBeNull();
    expect(container.querySelector(".tr-row.other")?.parentElement?.nextElementSibling?.firstElementChild).toBe(summary);
    const api = new FakeApi();
    act(() => useSettings.getState().set({ ...api.seed.settings, chat: { ...api.seed.settings.chat, turn_diffs: false } }));
    expect(screen.queryByRole("region", { name: "Turn changes" })).toBeNull();
  });
});
