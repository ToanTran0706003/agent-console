import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { LedgerReviewDialog } from "./LedgerReviewDialog";

beforeEach(() => setLanguage("en"));

// S-LG-4
it("drafts, edits and writes", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={onClose} />);
  const box = await screen.findByRole("textbox", { name: /ledger entry/i });
  expect((box as HTMLTextAreaElement).value.startsWith("## TICKET-12")).toBe(true);
  await user.clear(box);
  await user.type(box, "## TICKET-12 — edited");
  await user.click(screen.getByRole("button", { name: "Write to ledger" }));
  expect(api.calls.at(-1)).toEqual({ name: "ledgerWrite", args: [expect.any(String), "## TICKET-12 — edited"] });
  expect(onClose).toHaveBeenCalledOnce();
  expect(useFlash.getState().text).toContain("docs/LEDGER.md");
});

it("shows the template fallback note", async () => {
  renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />);
  expect(await screen.findByText("Drafted from the template only: browser demo has no agent")).toBeInTheDocument();
});

it("keeps the dialog open and shows the error when writing fails", async () => {
  const api = new FakeApi();
  api.failNext("ledgerWrite", "[ledger_path_outside_project] Ledger path must stay inside the project folder");
  const onClose = vi.fn();
  const { user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={onClose} />, api);
  await screen.findByRole("textbox");
  await user.click(screen.getByRole("button", { name: "Write to ledger" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Ledger path must stay inside the project folder");
  expect(onClose).not.toHaveBeenCalled();
});

it("write is disabled for empty or whitespace text", async () => {
  const { user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />);
  const box = await screen.findByRole("textbox");
  await user.clear(box);
  expect(screen.getByRole("button", { name: "Write to ledger" })).toBeDisabled();
  await user.type(box, "  \n");
  expect(screen.getByRole("button", { name: "Write to ledger" })).toBeDisabled();
});

it("previews edited Markdown and keeps the edit text", async () => {
  const { user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />);
  const box = await screen.findByRole("textbox");
  await user.clear(box);
  await user.type(box, "## Edited heading\n\n**fix**");
  await user.click(screen.getByRole("tab", { name: "Preview" }));
  expect(screen.getByRole("heading", { name: "Edited heading" })).toBeInTheDocument();
  expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  await user.click(screen.getByRole("tab", { name: "Edit" }));
  expect(screen.getByRole("textbox")).toHaveValue("## Edited heading\n\n**fix**");
});

it("discards and closes; a discard failure remains inline", async () => {
  const api = new FakeApi();
  api.failNext("ledgerDiscard", "discard failed");
  const onClose = vi.fn();
  const { user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={onClose} />, api);
  await screen.findByRole("textbox");
  await user.click(screen.getByRole("button", { name: "Discard" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("discard failed");
  expect(onClose).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Discard" }));
  expect(api.calls.at(-1)).toEqual({ name: "ledgerDiscard", args: [expect.any(String)] });
  expect(onClose).toHaveBeenCalledOnce();
});

it("shows drafting and agent source, ignores a draft arriving after close", async () => {
  const api = new FakeApi();
  const result = await api.ledgerDraft("s-ticket", false);
  let resolve!: (r: typeof result) => void;
  vi.spyOn(api, "ledgerDraft").mockImplementation(() => new Promise(r => { resolve = r; }));
  const { unmount } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />, api);
  expect(screen.getByText("Drafting ledger entry…")).toBeInTheDocument();
  await waitFor(() => expect(resolve).toBeDefined());
  await act(async () => resolve({ ...result, source: "agent", note: null }));
  expect(await screen.findByText("Drafted by Claude from the session")).toBeInTheDocument();
  unmount();
});

it("S-GL-12 reports drafting failure and retries", async () => {
  const api = new FakeApi();
  api.failNext("ledgerDraft", "draft failed");
  const { user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />, api);
  expect(await screen.findByRole("alert")).toHaveTextContent("draft failed");
  expect(screen.getByRole("heading", { name: "Could not load the ledger draft" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByRole("textbox")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});
