import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { renderWithApi } from "../test/render";
import { useUnsent } from "../state/unsent";
import { Delivery } from "./Delivery";
import { FakeApi } from "../ipc/fake";
import { PendingSendStatus } from "./PendingSend";

test("an unconfirmed send explains uncertainty", () => {
  renderWithApi(<PendingSendStatus sessionId="s" />);
  const draft = { text: "keep me", attachments: ["notes.txt"] };
  act(() => {
    useUnsent.getState().beginSend("s", draft, false, 0, "transcript");
    useUnsent.getState().markUncertain("s", draft);
  });
  expect(screen.getByRole("status")).toHaveTextContent("Chưa rõ đã gửi hay chưa");
});

const item = { id: "attempt-1", session_id: "s", state: "attempted" as const, error: null, request_id: null };
const refresh = async () => {};

test("warn before retry, cancel safely, and send once on double click", () => {
  const api = new FakeApi();
  const row = { item, seq: 1, retry: "retry" as const };
  api.deliveries = [row];
  renderWithApi(<Delivery row={row} refresh={refresh} />, api);
  const button = screen.getByRole("button", { name: "Gửi lại" });
  fireEvent.click(button);
  const dialog = screen.getByRole("alertdialog");
  expect(dialog).toHaveTextContent("Agent có thể đã nhận nội dung này. Gửi lại?");
  fireEvent.click(within(dialog).getByRole("button", { name: "Huỷ" }));
  expect(api.calls.filter(c => c.name === "deliveryRetry")).toHaveLength(0);
  fireEvent.click(button);
  const retry = within(screen.getByRole("alertdialog")).getByRole("button", { name: "Gửi lại" });
  fireEvent.click(retry);
  fireEvent.click(retry);
  expect(api.calls.filter(c => c.name === "deliveryRetry")).toHaveLength(1);
});

test("secret and ended requests never offer retry", async () => {
  const row = { item: { ...item, request_id: "ask-1", state: "failed" as const }, seq: 2, retry: "reenter" as const };
  const { api, user, rerender } = renderWithApi(<Delivery row={row} refresh={refresh} />);
  api.deliveries = [row];
  expect(screen.getByText("Hãy trả lời lại câu hỏi này")).toBeVisible();
  rerender(<Delivery row={{ ...row, retry: "ended" }} refresh={refresh} />);
  expect(screen.getByText("Yêu cầu này đã kết thúc")).toBeVisible();
  expect(screen.queryByText("Gửi lại")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Bỏ" }));
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Bỏ" }));
  expect(api.deliveries).toHaveLength(0);
});

test("an attempted send remains recoverable by its causal row until confirmed", async () => {
  const api = new FakeApi();
  api.holdNextReceipt = true;
  const outcome = await api.sessionSend("s-wait", "slow", [], true, "client-1");
  const [row] = await api.deliveryList("s-wait");
  expect(outcome).toEqual({ type: "attempted", id: row!.item.id });
  expect(row!.seq).toBe(api.seed.transcripts["s-wait"]!.at(-1)!.seq);
  expect(await api.sessionSend("s-wait", "slow", [], true, "client-1")).toEqual(outcome);
  expect(await api.deliveryList("s-wait")).toHaveLength(1);
});
