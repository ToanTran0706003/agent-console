import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useLedgerEdits } from "../../state/ledgerEdits";
import { useProjects } from "../../state/projects";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { LedgerReviewDialog } from "./LedgerReviewDialog";

beforeEach(() => setLanguage("en"));
afterEach(() => useLedgerEdits.getState().remove("s-ticket"));

const EDITS_KEY = "ac.ledgerEdits.v2";

// S-LG-4
it("drafts, edits and writes", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={onClose} />);
  const box = await screen.findByRole("textbox", { name: /ledger entry/i });
  expect((box as HTMLTextAreaElement).value.startsWith("## TICKET-12")).toBe(true);
  await user.clear(box);
  await user.type(box, "## TICKET-12 — edited");
  expect(useLedgerEdits.getState().bySession["s-ticket"]?.text).toBe("## TICKET-12 — edited");
  await user.click(screen.getByRole("button", { name: "Write to ledger" }));
  expect(api.calls.at(-1)).toEqual({ name: "ledgerWrite", args: [expect.any(String), "## TICKET-12 — edited"] });
  expect(onClose).toHaveBeenCalledOnce();
  expect(useFlash.getState().text).toContain("docs/LEDGER.md");
  expect(localStorage.getItem(EDITS_KEY)).toBeNull();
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
  const box = await screen.findByRole("textbox");
  await user.type(box, " Keep this edit");
  await user.click(screen.getByRole("button", { name: "Write to ledger" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Ledger path must stay inside the project folder");
  expect(onClose).not.toHaveBeenCalled();
  expect(useLedgerEdits.getState().bySession["s-ticket"]?.text).toMatch(/ Keep this edit$/);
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
  const box = await screen.findByRole("textbox");
  await user.clear(box);
  await user.type(box, "Discard this edit");
  await user.click(screen.getByRole("button", { name: "Discard" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("discard failed");
  expect(onClose).not.toHaveBeenCalled();
  expect(useLedgerEdits.getState().bySession["s-ticket"]?.text).toBe("Discard this edit");
  await user.click(screen.getByRole("button", { name: "Discard" }));
  expect(api.calls.at(-1)).toEqual({ name: "ledgerDiscard", args: [expect.any(String)] });
  expect(onClose).toHaveBeenCalledOnce();
  expect(localStorage.getItem(EDITS_KEY)).toBeNull();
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
  expect(screen.getByRole("button", { name: "Try again" })).toHaveFocus();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByRole("textbox")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-LG-3
it("reopen_shows_edited_draft", async () => {
  const api = new FakeApi();
  const dialog = <LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />;
  const first = renderWithApi(dialog, api);
  const box = await screen.findByRole("textbox");
  await first.user.clear(box);
  await first.user.type(box, "My edited draft");
  await first.user.click(screen.getByRole("button", { name: "Close" }));
  first.rerender(<></>);

  first.rerender(dialog);
  expect(await screen.findByRole("textbox"), "Reopening must show the unsent edits").toHaveValue("My edited draft");

  first.rerender(<></>);
  const stored = localStorage.getItem(EDITS_KEY);
  expect(stored).not.toBeNull();
  useLedgerEdits.getState().remove("s-ticket");
  expect(useLedgerEdits.getState().bySession["s-ticket"]).toBeUndefined();
  localStorage.setItem(EDITS_KEY, stored!);
  await useLedgerEdits.persist.rehydrate();

  first.rerender(dialog);
  expect(await screen.findByRole("textbox"), "Rehydrating must restore the unsent edits").toHaveValue("My edited draft");
  expect(api.calls.filter(c => c.name === "ledgerDraft").map(c => c.args)).toEqual([
    ["s-ticket", false], ["s-ticket", false], ["s-ticket", false],
  ]);
});

// S-LG-3
it("redraft_confirms_when_edited", async () => {
  setLanguage("vi");
  const { api, user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />);
  const box = await screen.findByRole("textbox");
  const generated = (box as HTMLTextAreaElement).value;
  await user.clear(box);
  await user.type(box, "My edited draft");
  const redraft = screen.queryByRole("button", { name: "Soạn lại" });
  expect(redraft, "Review must offer Soạn lại").toBeInTheDocument();
  await user.click(redraft!);
  const warning = "Soạn lại sẽ thay thế bản nháp bạn đã sửa.";
  expect(screen.getByText(warning)).toBeVisible();
  expect(redraft).toHaveAccessibleDescription(warning);
  const keep = screen.getByRole("button", { name: "Giữ bản đang sửa" });
  expect(keep).toHaveFocus();
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
  const fresh = { name: "ledgerDraft", args: ["s-ticket", true] };
  expect(api.calls).not.toContainEqual(fresh);

  await user.keyboard("{Enter}");
  expect(box).toHaveValue("My edited draft");
  expect(useLedgerEdits.getState().bySession["s-ticket"]?.text).toBe("My edited draft");
  expect(api.calls).not.toContainEqual(fresh);

  await user.click(redraft!);
  await user.tab();
  expect(redraft).toHaveFocus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(box).toHaveValue(generated));
  expect(box).toHaveFocus();
  expect(api.calls.filter(call => call.name === fresh.name && call.args[1] === true)).toEqual([fresh]);
  expect(localStorage.getItem(EDITS_KEY)).toBeNull();
});

// S-LG-3
it("failed_redraft_keeps_the_ledger_edit", async () => {
  const { api, user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />);
  const box = await screen.findByRole("textbox");
  await user.clear(box);
  await user.type(box, "My edited draft");
  api.failNext("ledgerDraft", "redraft failed");
  await user.click(screen.getByRole("button", { name: "Draft again" }));
  await user.click(screen.getByRole("button", { name: "Draft again" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("redraft failed");
  expect(box).toHaveValue("My edited draft");
  expect(useLedgerEdits.getState().bySession["s-ticket"]?.text).toBe("My edited draft");
  expect(screen.getByRole("button", { name: "Draft again" })).toHaveFocus();
});

// S-LG-4
it("dialog_names_file_and_uncommitted", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  api.seed.projects.find(project => project.id === "c")!.config.ledger!.path = "tickets/WORK.md";
  renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />, api);
  await screen.findByRole("textbox");
  expect(screen.getByRole("dialog")).toHaveTextContent(
    "Ghi vào tickets/WORK.md trong thư mục chính của dự án. Bạn tự commit thay đổi này.",
  );
});

// S-LG-3
it("reopen_drops_an_edit_for_a_written_draft", async () => {
  const api = new FakeApi();
  const { draft: draftA } = await api.ledgerDraft("s-ticket", false);
  const dialog = <LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />;
  const view = renderWithApi(dialog, api);
  await view.user.type(await screen.findByRole("textbox"), " Edit for draft A");
  view.rerender(<></>);
  await api.ledgerWrite(draftA.id, draftA.body_md);
  expect(localStorage.getItem(EDITS_KEY)).toContain("Edit for draft A");
  const { draft: draftB } = await api.ledgerDraft("s-ticket", false);
  expect(draftB.id).not.toBe(draftA.id);

  view.rerender(dialog);
  expect(await screen.findByRole("textbox")).toHaveValue(draftB.body_md);
  expect(localStorage.getItem(EDITS_KEY)).toBeNull();
  await view.user.click(screen.getByRole("button", { name: "Write to ledger" }));
  expect(api.calls.at(-1)).toEqual({ name: "ledgerWrite", args: [draftB.id, draftB.body_md] });
});

// S-LG-4
it("destination_updates_from_the_projects_store", async () => {
  const { api, user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />);
  await screen.findByRole("textbox");
  expect(screen.getByRole("dialog")).toHaveAccessibleDescription(
    "Writes to docs/LEDGER.md in the project’s main folder. You’ll need to commit the change yourself.",
  );
  api.seed.projects.find(project => project.id === "c")!.config.ledger!.path = "tickets/CURRENT.md";
  const projects = await api.projectsList();
  act(() => useProjects.getState().setAll(projects));

  expect(screen.getByRole("dialog")).toHaveAccessibleDescription(/tickets\/CURRENT\.md/);
  const write = api.ledgerWrite.bind(api);
  vi.spyOn(api, "ledgerWrite").mockImplementation(async (id, body) => {
    const written = await write(id, body);
    projects.find(project => project.id === "c")!.config.ledger!.path = "tickets/LATER.md";
    useProjects.getState().setAll([...projects]);
    return written;
  });
  await user.click(screen.getByRole("button", { name: "Write to ledger" }));
  expect(useFlash.getState().text).toBe("Written to tickets/CURRENT.md");
});

// S-LG-3
it("close_button_closes_the_dialog_while_the_redraft_confirm_is_open", async () => {
  const onClose = vi.fn();
  const { user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={onClose} />);
  const box = await screen.findByRole("textbox");
  await user.type(box, " My edit");
  await user.click(screen.getByRole("button", { name: "Draft again" }));
  expect(screen.getByRole("button", { name: "Keep edited draft" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Close" }));
  await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
});

// S-LG-3
it("escape_cancels_redraft_without_exiting_the_dialog", async () => {
  const onClose = vi.fn();
  const { user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={onClose} />);
  const box = await screen.findByRole("textbox");
  await user.type(box, " My edit");
  const redraft = screen.getByRole("button", { name: "Draft again" });
  await user.click(redraft);
  expect(screen.getByRole("button", { name: "Keep edited draft" })).toHaveFocus();
  expect(redraft).toHaveAccessibleDescription("Drafting again will replace your edited draft.");
  const dialog = screen.getByRole("dialog");
  const animate = vi.fn<HTMLElement["animate"]>(() => ({
    finished: Promise.resolve(), cancel: vi.fn(),
  }) as unknown as Animation);
  dialog.animate = animate;

  await user.keyboard("{Escape}");
  expect(animate).not.toHaveBeenCalled();
  expect(onClose).not.toHaveBeenCalled();
  expect(dialog).toBeVisible();
  expect(redraft).toHaveFocus();
  expect(screen.getByRole("button", { name: "Write to ledger" })).toBeEnabled();
  expect((box as HTMLTextAreaElement).value).toMatch(/ My edit$/);
});

// S-LG-3
it.each(["Edit", "Preview", "Retry"])("redraft_restores_focus_to_%s", async target => {
  const { api, user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={vi.fn()} />);
  await screen.findByRole("textbox");
  if (target === "Preview") await user.click(screen.getByRole("tab", { name: "Preview" }));
  if (target === "Retry") api.failNext("ledgerDraft", "redraft failed");
  await user.click(screen.getByRole("button", { name: "Draft again" }));

  await waitFor(() => expect(screen.getByRole("button", { name: "Draft again" })).toBeEnabled());
  if (target === "Retry") expect(screen.getByRole("alert")).toHaveTextContent("redraft failed");
  const expected = target === "Edit" ? screen.getByRole("textbox")
    : target === "Preview" ? screen.getByRole("tab", { name: "Preview", selected: true })
    : screen.getByRole("button", { name: "Draft again" });
  expect(expected).toHaveFocus();
});
