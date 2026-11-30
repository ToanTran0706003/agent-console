import { act, screen } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useLedger } from "../../state/ledger";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { LedgerReviewDialog } from "../ledger/LedgerReviewDialog";
import { DetailsPane } from "./DetailsPane";

beforeEach(() => setLanguage("en"));

function Harness({ sessionId }: { sessionId: string }) {
  const reviewId = useLedger(s => s.reviewSessionId);
  return <>
    <DetailsPane sessionId={sessionId} />
    {reviewId ? <LedgerReviewDialog sessionId={reviewId} onClose={() => useLedger.getState().closeReview()} /> : null}
  </>;
}

async function renderDetails(sessionId: string, api = new FakeApi()) {
  const result = renderWithApi(<Harness sessionId={sessionId} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
    useUi.getState().setDetailsTab("details");
  });
  return result;
}

// S-LG-3
it("opens the existing ledger review for the ticket session on project c", async () => {
  const { api, user } = await renderDetails("s-ticket");
  await user.click(screen.getByRole("button", { name: "Draft ledger entry" }));
  expect(useLedger.getState().reviewSessionId).toBe("s-ticket");
  expect(await screen.findByRole("dialog", { name: "Ledger entry · TICKET-12" })).toBeInTheDocument();
  expect((await screen.findByRole<HTMLTextAreaElement>("textbox", { name: "Ledger entry · TICKET-12" })).value).toContain("## TICKET-12");
  expect(api.calls).toContainEqual({ name: "ledgerDraft", args: ["s-ticket", false] });
});

it("hides the button for a session without a ticket on a ledger project", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-ticket")!.ticket = null;
  await renderDetails("s-ticket", api);
  expect(screen.getByRole("complementary", { name: "Session details" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Draft ledger entry" })).not.toBeInTheDocument();
});

it("hides the button when the ticket's project has no ledger config", async () => {
  const api = new FakeApi();
  api.seed.projects.find(p => p.id === "c")!.config.ledger = null;
  await renderDetails("s-ticket", api);
  expect(screen.getByRole("complementary", { name: "Session details" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Draft ledger entry" })).not.toBeInTheDocument();
});

// S-LG-3
it("offers drafting before Done and without a worktree", async () => {
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-ticket")!, { state: "working", work_status: "in_progress", worktree: null });
  await renderDetails("s-ticket", api);
  expect(screen.getByRole("button", { name: "Draft ledger entry" })).toBeInTheDocument();
});

it("uses the Vietnamese draft button label", async () => {
  setLanguage("vi");
  await renderDetails("s-ticket");
  expect(screen.getByRole("button", { name: "Soạn mục sổ công việc" })).toBeInTheDocument();
});
