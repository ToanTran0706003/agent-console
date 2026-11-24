import { useState } from "react";
import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useLedger } from "../../state/ledger";
import { wireStores } from "../../state/wire";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { LedgerReviewDialog } from "../ledger/LedgerReviewDialog";
import { SessionCard } from "./SessionCard";
import { SessionMenu } from "./SessionMenu";

beforeEach(() => setLanguage("en"));
const card = { session: mkSession({ id: "s1", ticket: "TICKET-12" }), layout: "detailed" as const, onOpen: vi.fn(), onContextMenu: vi.fn() };

// S-LG-4
it("shows not logged / logged chips from badges", () => {
  renderWithApi(<SessionCard {...card} />);
  act(() => useLedger.setState({ badges: { s1: { session_id: "s1", logged: false, not_logged: true, tried: 0 } } }));
  expect(screen.getByText("not logged")).toBeInTheDocument();
  act(() => useLedger.setState({ badges: { s1: { session_id: "s1", logged: true, not_logged: false, tried: 0 } } }));
  expect(screen.getByText("logged")).toBeInTheDocument();
  expect(screen.queryByText("not logged")).not.toBeInTheDocument();
});

function Harness({ api }: { api: FakeApi }) {
  const [menu, setMenu] = useState(true);
  const id = useLedger(s => s.reviewSessionId);
  return <>{menu && <SessionMenu session={api.sessions.find(s => s.id === "s-ticket")!} x={0} y={0} onClose={() => setMenu(false)} />}
    {id && <LedgerReviewDialog sessionId={id} onClose={() => useLedger.getState().closeReview()} />}</>;
}

// S-LG-3
it("moving an eligible session to Done opens the ledger review", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<Harness api={api} />, api);
  await user.click(screen.getByRole("menuitemradio", { name: "Done" }));
  expect(await screen.findByRole("dialog", { name: "Ledger entry · TICKET-12" })).toBeInTheDocument();
});

it("does not review logged or unconfigured sessions when moved to Done", async () => {
  const api = new FakeApi();
  const draft = await api.ledgerDraft("s-ticket", false);
  await api.ledgerWrite(draft.draft.id, draft.draft.body_md);
  const { user } = renderWithApi(<Harness api={api} />, api);
  await user.click(screen.getByRole("menuitemradio", { name: "Done" }));
  await waitFor(() => expect(api.calls.at(-1)?.name).toBe("ledgerBadges"));
  expect(useLedger.getState().reviewSessionId).toBeNull();
});

it("loads badges on wiring, refreshes on session changes, handles ledger events and unsubscribes", async () => {
  const { api } = renderWithApi(<SessionCard {...card} />);
  let off!: () => void;
  await act(async () => { off = wireStores(api); });
  expect(useLedger.getState().badges["s-ticket"]?.not_logged).toBe(true);
  const result = await api.ledgerDraft("s-ticket", false);
  await act(async () => { await api.ledgerWrite(result.draft.id, result.draft.body_md); });
  expect(useLedger.getState().badges["s-ticket"]?.logged).toBe(true);
  const count = api.calls.filter(c => c.name === "ledgerBadges").length;
  await act(async () => { await api.sessionUpdate("s-ticket", { work_status: "in_review" }); });
  expect(api.calls.filter(c => c.name === "ledgerBadges")).toHaveLength(count + 1);
  off();
  api.emit("ledger-changed", { session_id: "s-ticket", logged: false, not_logged: true, tried: 5 });
  expect(useLedger.getState().badges["s-ticket"]?.logged).toBe(true);
});
