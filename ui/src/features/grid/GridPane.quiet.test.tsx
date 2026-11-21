import { act, screen, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { renderWithApi } from "../../test/render";
import { SplitView } from "./SplitView";

beforeEach(() => setLanguage("vi"));

async function grid(api = new FakeApi()) {
  renderWithApi(<SplitView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  return screen.findAllByRole("group");
}
const paneOf = (list: HTMLElement[], id: string) => list.find(p => p.dataset.sessionId === id)!;

// S-SV-1
test("a session asleep with nothing unread is a compact pane: its title, its state and the reply box, no block to read", async () => {
  const list = await grid();
  const asleep = paneOf(list, "s-sleep");
  expect(asleep).toHaveClass("quiet");
  expect(within(asleep).getByRole("button", { name: "Dò lỗi bằng terminal" })).toBeInTheDocument();
  expect(within(asleep).getByText("Đang ngủ")).toBeInTheDocument();
  expect(asleep.querySelector(".gp-need")).toBeNull();
  for (const id of ["s-perm", "s-wait", "s-a2", "s-run", "s-start", "s-exit"]) expect(paneOf(list, id)).not.toHaveClass("quiet");
});

// S-SV-1
test("a session asleep with a turn the user has not seen keeps its full pane", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-sleep")!.unread = true;
  const list = await grid(api);
  expect(paneOf(list, "s-sleep")).not.toHaveClass("quiet");
  // its preview block shows once there is something in it: an empty one is not drawn (user, 21/11/2026)
  expect(paneOf(list, "s-sleep").querySelector(".gp-act")).not.toBeNull();
});
