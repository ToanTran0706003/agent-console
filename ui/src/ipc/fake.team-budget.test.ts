import { expect, test } from "vitest";
import type { TeamView } from "../bindings/TeamView";
import { mkSession } from "../test/factories";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-TEAM-15
test("fake_team_budget_set", async () => {
  const seed = defaultSeed();
  seed.settings.team.token_budget = 200;
  seed.sessions.push(
    mkSession({ id: "lead", team: { role: "lead" } }),
    mkSession({ id: "other", team: { role: "lead" } }),
    mkSession({ id: "worker", state: "working", team: { role: "worker", lead_id: "lead" } }),
    mkSession({ id: "other-worker", state: "working", team: { role: "worker", lead_id: "other" } }),
  );
  seed.transcripts.lead = [{ seq: 1, at: "2026-11-19T00:00:00Z", event: {
    type: "turn_completed", input_tokens: 75, output_tokens: 25, cost_usd: null, duration_ms: null,
  } }];
  const api = new FakeApi(seed);
  const views: TeamView[] = [];
  api.on("team-changed", view => views.push(view));

  expect(await api.teamView("lead")).toMatchObject({ token_budget: 200, budget_custom: false, paused: false });
  const paused = await api.teamBudgetSet("lead", 100);
  expect(paused).toMatchObject({ tokens_used: 100, token_budget: 100, budget_custom: true, paused: true, running: 0 });
  expect(views.at(-1)).toEqual(paused);
  expect(await api.teamView("other")).toMatchObject({ token_budget: 200, paused: false, running: 1 });
  await api.sessionWake("worker");
  expect(await api.teamBudgetSet("lead", 99)).toMatchObject({ paused: true, running: 1 });
  expect(await api.teamBudgetSet("lead", 101)).toMatchObject({ paused: false });
  expect(await api.teamBudgetSet("lead", 0)).toMatchObject({ token_budget: 0, budget_custom: true, paused: false });
  api.seed.settings.team.token_budget = 100;
  expect(await api.teamBudgetSet("lead", null)).toMatchObject({ token_budget: 100, budget_custom: false, paused: true, running: 0 });
  await api.teamBudgetSet("lead", 150);
  await api.sessionDelete("lead", false);
  api.seed.sessions.push(mkSession({ id: "lead", team: { role: "lead" } }));
  expect(await api.teamView("lead")).toMatchObject({ token_budget: 100, budget_custom: false });
});
