import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

it("fake ledgerDraft returns a template draft for a seeded ticket session", async () => {
  const api = new FakeApi(defaultSeed());
  const result = await api.ledgerDraft("s-ticket", false);
  expect(result.draft).toMatchObject({ session_id: "s-ticket", project_id: "c", ticket: "TICKET-12", status: "draft", written_at: null });
  expect(result.draft.body_md.startsWith("## TICKET-12")).toBe(true);
  expect(result.draft.body_md).toContain("- **Symptom**: unknown");
  expect(result.source).toBe("template");
  expect(result.note).toBeTruthy();
  expect(api.calls.at(-1)).toEqual({ name: "ledgerDraft", args: ["s-ticket", false] });
  expect((await api.ledgerDraft("s-ticket", true)).draft.id).not.toBe(result.draft.id);
});

it("draft substitutes the configured template once and keeps unknown placeholders", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-ticket")!.title = "Gift {fix}";
  api.seed.projects.find(p => p.id === "c")!.config.ledger!.template = "{title}\n{ticket} {fix} {other} {constructor} {{title}} {rejected}";
  const result = await api.ledgerDraft("s-ticket", false);
  expect(result.draft.body_md).toBe("## TICKET-12 — Gift {fix}\n\nGift {fix}\nTICKET-12 unknown {other} {constructor} {{title}}   - none");
});

// S-GL-13
it("draft refuses unknown sessions, missing tickets and unconfigured ledgers", async () => {
  const api = new FakeApi();
  await expect(api.ledgerDraft("missing", false)).rejects.toThrow("not found: session missing");
  await expect(api.ledgerDraft("s-a1", false)).rejects.toThrow("[ticket_missing] Session has no ticket");
  await expect(api.ledgerDraft("s-wait", false)).rejects.toThrow("Ledger is not configured for this project");
});

it("prior lookup uses the project pattern and exact ticket section", async () => {
  const api = new FakeApi();
  const prior = await api.ledgerPriorForText("c", "TICKET-12 again");
  expect(prior?.ticket).toBe("TICKET-12");
  expect(prior?.section.last_retest).toBe("2026-11-16. Commit `abc123`.");
  expect(prior?.section.rejected).toEqual([
    { approach: "merge by product code", evidence: "same bug" },
    { approach: "round in the view", evidence: "export still differs" },
  ]);
  for (const text of ["TICKET-1", "TICKET-99", "no ticket"]) expect(await api.ledgerPriorForText("c", text)).toBeNull();
  expect(api.calls.at(-1)).toEqual({ name: "ledgerPriorForText", args: ["c", "no ticket"] });
  expect(await api.ledgerPriorForText("a", "TICKET-12")).toBeNull();
  api.seed.projects.find(p => p.id === "c")!.config.ledger = null;
  expect(await api.ledgerPriorForText("c", "TICKET-12")).toBeNull();
});

it("prior lookup reads in-memory Markdown, including CRLF and Vietnamese inline rejection", async () => {
  const seed = defaultSeed();
  seed.ledgerFiles = { c: "# Ledger\r\n\r\n## TICKET-1 — other\r\n\r\n## TICKET-12: Gift\r\n- **ĐÃ THỬ, KHÔNG DÙNG**: combine rows because still duplicates\r\n" };
  const api = new FakeApi(seed);
  expect((await api.ledgerPriorForText("c", "TICKET-12"))?.section).toMatchObject({
    ticket: "TICKET-12", heading: "TICKET-12: Gift", last_retest: null,
    rejected: [{ approach: "combine rows", evidence: "still duplicates" }],
  });
  seed.ledgerFiles = {};
  expect(await api.ledgerPriorForText("c", "TICKET-12")).toBeNull();
});

// S-LG-5
it("new fake sessions on a known ticket receive the prior-work notice", async () => {
  const api = new FakeApi();
  const session = await api.sessionCreate({
    project_id: "c", name: "TICKET-12 again", repo_id: null, host_id: null, base_ref: null,
    branch: null, agent: "claude", mode: "chat", account_id: null, parent_id: null, note: null,
  });
  expect(session.ticket).toBe("TICKET-12");
  const { items } = await api.sessionOpen(session.id);
  expect(items[0]?.event).toMatchObject({ type: "notice", text: expect.stringContaining("Prior work on TICKET-12 (from the project ledger):\nLast retest: ") });
  expect(items[0]?.event).toMatchObject({ text: expect.stringContaining("- merge by product code (evidence: same bug)") });
});

it("ledger methods support failNext without applying the call", async () => {
  const api = new FakeApi();
  api.failNext("ledgerDraft", "draft failed");
  await expect(api.ledgerDraft("s-ticket", false)).rejects.toThrow("draft failed");
  expect((await api.ledgerDraft("s-ticket", false)).draft.ticket).toBe("TICKET-12");
  api.failNext("ledgerPriorForText", "read failed");
  await expect(api.ledgerPriorForText("c", "TICKET-12")).rejects.toThrow("read failed");
});
