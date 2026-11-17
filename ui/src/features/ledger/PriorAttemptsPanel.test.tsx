import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { PriorAttempts } from "../../bindings/PriorAttempts";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "../create/CreateWorktreeDialog";
import { PriorAttemptsPanel } from "./PriorAttemptsPanel";

beforeEach(() => { setLanguage("en"); vi.useFakeTimers(); });
afterEach(() => vi.useRealTimers());
const advance = async (ms = 300) => { await act(async () => { await vi.advanceTimersByTimeAsync(ms); }); };

// S-LG-5
it("shows prior attempts for a matching ticket after debounce", async () => {
  const { api } = renderWithApi(<PriorAttemptsPanel projectId="c" text="TICKET-12 again" />);
  await advance(299);
  expect(api.calls).toEqual([]);
  await advance(1);
  expect(screen.getByText("TICKET-12 was worked on before")).toBeInTheDocument();
  expect(screen.getByText("merge by product code — same bug")).toBeInTheDocument();
  expect(screen.getByText("Last retest: 2026-11-16. Commit `abc123`.")).toBeInTheDocument();
  expect(screen.getByText("Tried, rejected (2)")).toBeInTheDocument();
  expect(screen.getByText("The agent gets this list with your first message.")).toBeInTheDocument();
});

it("renders nothing without a match", async () => {
  const { container } = renderWithApi(<PriorAttemptsPanel projectId="c" text="triton" />);
  await advance(400);
  expect(container).toBeEmptyDOMElement();
});

it("debounces edits and clears prior results immediately on text or project changes", async () => {
  const { api, container, rerender } = renderWithApi(<PriorAttemptsPanel projectId="c" text="TICKET-1" />);
  await advance(200);
  rerender(<PriorAttemptsPanel projectId="c" text="TICKET-12" />);
  await advance();
  expect(api.calls).toEqual([{ name: "ledgerPriorForText", args: ["c", "TICKET-12"] }]);
  expect(screen.getByText("TICKET-12 was worked on before")).toBeInTheDocument();
  rerender(<PriorAttemptsPanel projectId="a" text="TICKET-12" />);
  expect(container).toBeEmptyDOMElement();
  await advance();
  expect(container).toBeEmptyDOMElement();
});

it("ignores late responses from old input and cancels pending lookups on unmount", async () => {
  const api = new FakeApi();
  let resolveOld!: (value: PriorAttempts | null) => void;
  const prior = await api.ledgerPriorForText("c", "TICKET-12");
  const lookup = vi.spyOn(api, "ledgerPriorForText").mockImplementationOnce(() => new Promise(resolve => { resolveOld = resolve; }));
  const { container, rerender, unmount } = renderWithApi(<PriorAttemptsPanel projectId="c" text="TICKET-12" />, api);
  await advance();
  rerender(<PriorAttemptsPanel projectId="c" text="no ticket" />);
  await advance();
  await act(async () => resolveOld(prior));
  expect(container).toBeEmptyDOMElement();
  rerender(<PriorAttemptsPanel projectId="c" text="TICKET-12" />);
  unmount();
  await advance();
  expect(lookup).toHaveBeenCalledTimes(2);
});

it("handles a failed lookup and can show the next result", async () => {
  const api = new FakeApi();
  api.failNext("ledgerPriorForText", "cannot read ledger");
  const { container, rerender } = renderWithApi(<PriorAttemptsPanel projectId="c" text="TICKET-12" />, api);
  await advance();
  expect(container).toBeEmptyDOMElement();
  rerender(<PriorAttemptsPanel projectId="c" text="TICKET-12 again" />);
  await advance();
  expect(screen.getByText("TICKET-12 was worked on before")).toBeInTheDocument();
});

it("localizes missing retest and evidence in Vietnamese", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  vi.spyOn(api, "ledgerPriorForText").mockResolvedValue({ ticket: "TICKET-12", section: {
    ticket: "TICKET-12", heading: "TICKET-12", body: "", last_retest: null,
    rejected: [{ approach: "merge rows", evidence: null }],
  } });
  renderWithApi(<PriorAttemptsPanel projectId="c" text="TICKET-12" />, api);
  await advance();
  expect(screen.getByText("TICKET-12 đã được xử lý trước đây")).toBeInTheDocument();
  expect(screen.getByText("Retest gần nhất: chưa ghi nhận")).toBeInTheDocument();
  expect(screen.getByText("merge rows — chưa ghi nhận")).toBeInTheDocument();
});

// S-LG-5
it("CreateWorktreeDialog passes its project and Create From text to the panel", async () => {
  const api = new FakeApi();
  renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api)]);
    useUi.getState().openCreate({ projectId: "c", name: "TICKET-12 again" });
  });
  await advance();
  expect(screen.getByText("TICKET-12 was worked on before")).toBeInTheDocument();
  const input = screen.getByLabelText(/Create From/);
  act(() => {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    setter.call(input, "no ticket");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await advance();
  expect(screen.queryByText("TICKET-12 was worked on before")).toBeNull();
});
