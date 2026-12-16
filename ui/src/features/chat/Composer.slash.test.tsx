import { act, screen, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import type { AgentCommand } from "../../bindings/AgentCommand";
import { FakeApi } from "../../ipc/fake";
import { FAKE_COMMANDS } from "../../ipc/fake.commands";
import { setLanguage } from "../../i18n";
import { useCommands } from "../../state/commands";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUnsent } from "../../state/unsent";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { noticeText } from "./group";
import { ChatView } from "../../next/ChatView";
import { t } from "../../i18n";

let off: (() => void) | undefined;
afterEach(() => {
  off?.();
  off = undefined;
  setLanguage("vi");
});

/** The chat view of `sessionId` with the stores `App` would have loaded; `wired` also gives it the core's events, as `App` does. */
async function renderChat(sessionId: string, { api = new FakeApi(), wired = false } = {}) {
  const view = renderWithApi(<ChatView sessionId={sessionId} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  if (wired) off = wireStores(api);
  return view;
}

const box = () => screen.getByRole("textbox", { name: /nhắn/i }) as HTMLTextAreaElement;
const list = () => screen.queryByRole("listbox", { name: "Lệnh của agent" });
const options = () => within(screen.getByRole("listbox", { name: "Lệnh của agent" })).getAllByRole("option");
const optionNames = () => options().map(o => o.querySelector(".slash-name")?.textContent);
const selected = () => options().find(o => o.getAttribute("aria-selected") === "true")?.querySelector(".slash-name")?.textContent;
const sends = (api: FakeApi) => api.calls.filter(c => c.name === "sessionSend");

const command = (name: string, description = ""): AgentCommand => ({ name, description, argument_hint: null, aliases: [] });
const VIETNAMESE: AgentCommand[] = [command("đơn-hàng", "Tóm tắt đơn hàng"), ...FAKE_COMMANDS];

// S-CH-10
test("typing a slash opens the list of the agent's commands: name, argument hint and description of each", async () => {
  const { user } = await renderChat("s-wait");
  expect(list()).toBeNull();
  await user.click(box());
  await user.keyboard("/");
  expect(optionNames()).toEqual(FAKE_COMMANDS.map(c => `/${c.name}`));
  const greet = options().find(o => o.textContent?.includes("/greet"))!;
  expect(greet).toHaveTextContent("<name>");
  expect(greet).toHaveTextContent("Greet someone by name (project)");
  expect(selected()).toBe("/shout"); // the first one is ready to be taken
  expect(box()).toHaveValue("/");
});

// S-CH-10
test("the list follows what is typed, and closes when the word ends, when it is not the first word, or when it is a path", async () => {
  const { user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/co");
  expect(optionNames()).toEqual(["/compact", "/context", "/usage"]); // usage: its alias is `cost`
  await user.keyboard("m");
  expect(optionNames()).toEqual(["/compact"]);
  await user.keyboard("{Backspace}{Backspace}{Backspace}");
  expect(optionNames()).toHaveLength(FAKE_COMMANDS.length);
  await user.keyboard("zzz");
  expect(list()).toBeNull(); // nothing matches: the text is just a message
  await user.clear(box());
  await user.keyboard("/greet world");
  expect(list()).toBeNull(); // the arguments follow the name
  await user.clear(box());
  await user.keyboard("see /compact");
  expect(list()).toBeNull();
  await user.clear(box());
  await user.keyboard("/usr/bin");
  expect(list()).toBeNull();
});

// S-CH-10
test("case and diacritics do not matter when a command is looked for", async () => {
  const api = new FakeApi();
  api.setCommands("s-wait", VIETNAMESE);
  const { user } = await renderChat("s-wait", { api });
  await user.click(box());
  await user.keyboard("/DON");
  expect(optionNames()).toEqual(["/đơn-hàng"]);
});

// S-CH-10
test("arrows move the highlight and wrap, and the box says which option is the active one", async () => {
  const { user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/");
  expect(box()).toHaveAttribute("aria-controls", screen.getByRole("listbox").id);
  expect(box()).toHaveAttribute("aria-activedescendant", options()[0]!.id);
  await user.keyboard("{ArrowDown}");
  expect(selected()).toBe("/greet");
  expect(box()).toHaveAttribute("aria-activedescendant", options()[1]!.id);
  await user.keyboard("{ArrowUp}{ArrowUp}");
  expect(selected()).toBe(`/${FAKE_COMMANDS.at(-1)!.name}`); // wrapped to the last one
  await user.keyboard("{ArrowDown}");
  expect(selected()).toBe("/shout"); // and back to the first
  expect(box()).toHaveValue("/"); // the arrows do not touch the text
});

// S-CH-10
test("Tab completes the highlighted command and leaves the cursor after it, ready for the arguments", async () => {
  const { api, user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/co{ArrowDown}{Tab}");
  expect(box()).toHaveValue("/context ");
  expect(list()).toBeNull();
  expect(box()).toHaveFocus();
  expect(box().selectionStart).toBe("/context ".length);
  expect(sends(api)).toHaveLength(0);
  await user.keyboard("now{Enter}");
  expect(sends(api).at(-1)?.args).toEqual(["s-wait", "/context now", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)]); // sent as it was typed
});

// S-CH-10
test("Enter on a word that is not a whole command completes the highlighted one instead of sending", async () => {
  const { api, user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/comp{Enter}");
  expect(box()).toHaveValue("/compact ");
  expect(sends(api)).toHaveLength(0);
  await user.keyboard("{Enter}");
  expect(sends(api).at(-1)?.args).toEqual(["s-wait", "/compact", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)]);
});

// S-CH-10
test("Enter on a command typed in full sends it unchanged, and so does one of its aliases", async () => {
  const { api, user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/compact{Enter}");
  expect(sends(api).at(-1)?.args).toEqual(["s-wait", "/compact", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)]);
  expect(box()).toHaveValue("");
  await user.keyboard("/cost{Enter}"); // `usage` answers to `cost`
  expect(sends(api).at(-1)?.args).toEqual(["s-wait", "/cost", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)]);
});

// S-CH-10
test("the command typed in full comes first, and once an arrow moves off it Enter takes the highlighted one", async () => {
  const api = new FakeApi();
  api.setCommands("s-wait", [command("reviewer"), command("review")]);
  const { user } = await renderChat("s-wait", { api });
  await user.click(box());
  await user.keyboard("/review");
  expect(optionNames()).toEqual(["/review", "/reviewer"]); // the whole name before the one that only starts with it
  expect(selected()).toBe("/review");
  await user.keyboard("{ArrowDown}{Enter}");
  expect(box()).toHaveValue("/reviewer ");
  expect(sends(api)).toHaveLength(0);
});

// S-CH-10
test("Ctrl+Enter steers what is in the box even while the list is open", async () => {
  const { api, user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/comp{Control>}{Enter}{/Control}");
  expect(sends(api).at(-1)?.args).toEqual(["s-wait", "/comp", [], true, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)]);
});

// S-CH-10
test("a click on a command picks it, and the box keeps the cursor", async () => {
  const { api, user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/");
  await user.click(options().find(o => o.textContent?.includes("/greet"))!);
  expect(box()).toHaveValue("/greet ");
  expect(list()).toBeNull();
  expect(box()).toHaveFocus();
  expect(sends(api)).toHaveLength(0);
});

// S-CH-10
test("moving the mouse over a command highlights it", async () => {
  const { user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/");
  await user.hover(options()[3]!);
  expect(selected()).toBe(`/${FAKE_COMMANDS[3]!.name}`);
});

// S-CH-10, S-CH-5
test("Esc closes the list and nothing else: the agent keeps working and the text stays", async () => {
  const { api, user } = await renderChat("s-run"); // a session that works: Esc would stop it
  await user.click(box());
  await user.keyboard("/co");
  expect(list()).not.toBeNull();
  await user.keyboard("{Escape}");
  expect(list()).toBeNull();
  expect(box()).toHaveValue("/co");
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
  await user.keyboard("{Escape}");
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false); // the box is not empty
  await user.keyboard("m"); // typing again brings it back
  expect(optionNames()).toEqual(["/compact"]);
});

// S-CH-10
test("the list goes when the box loses the cursor and is back when it has it again", async () => {
  const { user } = await renderChat("s-wait");
  await user.click(box());
  await user.keyboard("/");
  expect(list()).not.toBeNull();
  await user.click(screen.getByRole("button", { name: "Đính kèm tệp" }));
  expect(list()).toBeNull();
  expect(box()).toHaveValue("/");
  await user.click(box());
  expect(list()).not.toBeNull();
});

// S-CH-10
test("a word left in the box waits for the cursor before it opens the list", async () => {
  const { user } = await renderChat("s-wait");
  act(() => useUnsent.getState().set("s-wait", { text: "/co" })); // what a session that was left and opened again has in its box
  expect(box()).toHaveValue("/co");
  expect(list()).toBeNull();
  await user.click(box());
  expect(optionNames()).toEqual(["/compact", "/context", "/usage"]);
});

// S-CH-10
test("the commands a new process reports replace the list while it is open", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  await user.click(box());
  await user.keyboard("/");
  expect(options()).toHaveLength(FAKE_COMMANDS.length);
  act(() => api.setCommands("s-wait", VIETNAMESE));
  expect(optionNames()).toEqual(VIETNAMESE.map(c => `/${c.name}`));
  expect(useCommands.getState().bySession["s-wait"]).toHaveLength(VIETNAMESE.length);
});

// S-CH-10
test("an agent with no command list gets one line of hint, and what is typed is sent as written", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-wait")!.agent = "codex";
  const { user } = await renderChat("s-wait", { api });
  await user.click(box());
  await user.keyboard("/");
  expect(screen.queryByRole("listbox")).toBeNull();
  const composer = within(box().closest<HTMLElement>(".composer")!);
  expect(composer.getByRole("status")).toHaveTextContent("Không có danh sách lệnh từ agent này. Bạn gõ gì, gửi nguyên văn.");
  await user.keyboard("compact");
  expect(composer.getByRole("status")).toBeInTheDocument();
  await user.keyboard("{Escape}");
  expect(composer.queryByRole("status")).toBeNull();
  await user.keyboard("{Enter}");
  expect(sends(api).at(-1)?.args).toEqual(["s-wait", "/compact", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)]);
});

// S-CH-10, S-GL-1
test("the hint and the list speak the interface language", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-run")!.agent = "codex";
  const codex = await renderChat("s-run", { api });
  await codex.user.click(screen.getByRole("textbox", { name: /message/i }));
  await codex.user.keyboard("/");
  expect(within(screen.getByRole("textbox", { name: /message/i }).closest<HTMLElement>(".composer")!).getByRole("status"))
    .toHaveTextContent("No command list from this agent. What you type is sent as written.");
  codex.unmount();
  const claude = await renderChat("s-wait");
  await claude.user.click(screen.getByRole("textbox", { name: /message/i }));
  await claude.user.keyboard("/");
  expect(screen.getByRole("listbox", { name: "Agent commands" })).toBeInTheDocument();
});

// S-CH-10
test("the composer asks the core for the list of its session, once", async () => {
  const { api } = await renderChat("s-wait");
  expect(api.calls.filter(c => c.name === "sessionCommands")).toEqual([{ name: "sessionCommands", args: ["s-wait"] }]);
  expect(useCommands.getState().bySession["s-wait"]).toEqual(FAKE_COMMANDS);
});

// S-CH-10
test("a compaction and a clear are told as notices in the language of the interface", () => {
  expect(noticeText("notice.compacted", t)).toBe("Đã nén cuộc trò chuyện: agent đã tóm tắt các tin cũ");
  expect(noticeText("notice.cleared", t)).toBe("Đã xoá cuộc trò chuyện: agent bắt đầu lại với ngữ cảnh trống");
  setLanguage("en");
  expect(noticeText("notice.compacted", t)).toBe("Conversation compacted: the agent summarised the older messages");
  expect(noticeText("notice.cleared", t)).toBe("Conversation cleared: the agent starts again with an empty context");
});
