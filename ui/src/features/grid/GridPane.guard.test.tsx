import { screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { GridPane } from "./GridPane";

function pane(hosted: boolean, host_id = "local") {
  const api = new FakeApi();
  const session = { ...api.sessions.find(s => s.id === "s-sleep")!, state: "waiting_input" as const, host_id };
  const onOpen = vi.fn();
  const { user } = renderWithApi(<GridPane session={session} peek={undefined} selected hosted={hosted}
    onOpen={onOpen} onSelect={vi.fn()} onAnswer={vi.fn()} inputRef={null} />, api);
  return { user, onOpen, api, box: screen.getByRole("textbox") };
}

test.each(["local", "ssh:remote", "wsl:guest"])("unhosted or remote %s keeps the draft and blocks both submit shortcuts", async host => {
  const { user, api, box, onOpen } = pane(host !== "local", host);
  await user.type(box, "yes{Enter}{Control>}{Enter}{/Control}");
  expect(box).toHaveValue("yes");
  expect(box).toHaveAttribute("aria-disabled", "true");
  expect(screen.getByText(/Không thể trả lời tại đây/)).toBeVisible();
  expect(api.calls.filter(c => ["ptyWrite", "terminalSendText", "sessionSend"].includes(c.name))).toEqual([]);
  await user.click(screen.getByRole("button", { name: "Mở terminal" }));
  expect(onOpen).toHaveBeenCalledOnce();
});

test("hosted refusal preserves yes and offers Open terminal without retry", async () => {
  const { user, api, box, onOpen } = pane(true);
  const send = vi.spyOn(api, "terminalSendText").mockRejectedValue(new Error("[input_refused_prompt] refused"));
  await user.type(box, "yes{Enter}");
  await waitFor(() => expect(box).toHaveValue("yes"));
  expect(send).toHaveBeenCalledWith("s-sleep", "yes");
  await user.click(screen.getByRole("button", { name: "Mở terminal" }));
  expect(onOpen).toHaveBeenCalledOnce();
  expect(send).toHaveBeenCalledOnce();
  expect(api.calls.some(c => c.name === "ptyWrite")).toBe(false);
});

test("unhosted terminal recovery allows discard but cannot send again", async () => {
  const { api, user } = pane(false);
  api.deliveries = [{ seq: 4, retry: "retry", item: { id: "d", session_id: "s-sleep", state: "failed", error: null, request_id: null } }];
  api.emit("delivery-changed", { session_id: "s-sleep" });
  expect(await screen.findByRole("button", { name: "Gửi lại" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: "Bỏ" }));
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Bỏ" }));
  await waitFor(() => expect(screen.queryByText("Không gửi được")).toBeNull());
  expect(api.calls.some(c => c.name === "deliveryRetry")).toBe(false);
});
