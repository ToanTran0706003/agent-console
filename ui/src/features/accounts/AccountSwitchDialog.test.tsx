import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { SwitchAsk } from "../../bindings/SwitchAsk";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { renderWithApi } from "../../test/render";
import { AccountDialogs } from "./AccountDialogs";

beforeEach(() => setLanguage("en"));

const ask = (id: string, account: string | null, sessions: [string, boolean][]): SwitchAsk => ({
  id, account_label: account, sessions: sessions.map(([title, resumes]) => ({ session_id: `s-${title}`, title, resumes })),
});

// S-AC-16: "Switched to <account>" names the account the terminals still use, lists them ticked when there are two or
// more (one that cannot resume says it starts a new conversation), and restarts only the ticked ones. A newer question
// replaces the open one; a single terminal gets no list, and Keep as is answers with nothing to restart.
test("the_switch_dialog_lists_and_restarts_the_ticked_sessions", async () => {
  const api = new FakeApi();
  api.seed.accounts.push(
    { id: "a", provider: "claude", label: "a@example.com", config_dir: "C:\\fake\\accounts\\claude-a", is_default: false },
    { id: "b", provider: "claude", label: "b@example.com", config_dir: "C:\\fake\\accounts\\claude-b", is_default: true },
  );
  const { user } = renderWithApi(<AccountDialogs />, api);
  await waitFor(() => expect(api.calls.some(call => call.name === "accountsList")).toBe(true));
  for (const title of ["one", "two", "three", "solo"]) {
    act(() => useSessions.getState().upsert({ ...structuredClone(api.seed.sessions[0]!), id: `s-${title}`, title, mode: "terminal", agent: "claude", account_id: "a" }));
  }
  act(() => api.emit("account-switch-ask", ask("old", null, [["one", true], ["two", true]])));
  expect(await screen.findByRole("dialog", { name: "Switched to System default" })).toBeInTheDocument();
  act(() => api.emit("account-switch-ask", ask("q1", "b@example.com", [["one", true], ["two", true], ["three", false]])));
  const dialog = await screen.findByRole("dialog", { name: "Switched to b@example.com" });
  expect(screen.queryByRole("dialog", { name: "Switched to System default" })).toBeNull();
  expect(dialog).toHaveAccessibleDescription("These Claude terminals still use a@example.com. Restart them to use b@example.com; each one continues its conversation.");
  const list = within(dialog).getByRole("list", { name: "Claude terminals to restart" });
  const boxes = within(list).getAllByRole("checkbox");
  expect(boxes.map(box => [box.closest("label")!.textContent, (box as HTMLInputElement).checked])).toEqual([
    ["one", true], ["two", true], ["threeStarts a new conversation", true],
  ]);
  await user.click(within(list).getByRole("checkbox", { name: "two" }));
  expect(within(dialog).getByText("You can change this in Settings > Accounts.")).toBeInTheDocument();
  await user.click(within(dialog).getByRole("button", { name: "Restart 2 sessions" }));
  expect(api.calls).toContainEqual({ name: "accountSwitchAnswer", args: ["q1", ["s-one", "s-three"], false] });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  // one terminal that cannot resume: no list, the body says it starts fresh; Keep as is with "Don't ask again"
  act(() => api.emit("account-switch-ask", ask("q2", "b@example.com", [["solo", false]])));
  const single = await screen.findByRole("dialog", { name: "Switched to b@example.com" });
  expect(single).toHaveAccessibleDescription("This Claude terminal still uses a@example.com. Restart it to use b@example.com; it starts a new conversation.");
  expect(within(single).queryByRole("list")).toBeNull();
  expect(within(single).getByRole("button", { name: "Restart session" })).toBeEnabled();
  await user.click(within(single).getByRole("checkbox", { name: /Don't ask again \(restart automatically\)/ }));
  await user.click(within(single).getByRole("button", { name: "Keep as is" }));
  expect(api.calls).toContainEqual({ name: "accountSwitchAnswer", args: ["q2", [], true] });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  // Vietnamese has no singular plural form, yet one terminal reads as one
  act(() => setLanguage("vi"));
  act(() => api.emit("account-switch-ask", ask("q3", null, [["solo", true]])));
  expect(await screen.findByRole("dialog", { name: "Đã chuyển sang Mặc định của hệ thống" })).toHaveAccessibleDescription(
    "Terminal Claude này vẫn đang dùng a@example.com. Khởi động lại để chuyển sang Mặc định của hệ thống; terminal tiếp tục cuộc trò chuyện của mình.",
  );
});
