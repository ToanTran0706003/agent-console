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

// S-TEAM-15
test("fake_global_team_budget_pauses_and_resumes_only_followers", async () => {
  const seed = defaultSeed();
  seed.settings.team.token_budget = 200;
  for (const id of ["following", "custom"]) {
    seed.sessions.push(
      mkSession({ id, team: { role: "lead" } }),
      mkSession({ id: `${id}-worker`, state: "working", team: { role: "worker", lead_id: id } }),
    );
    seed.transcripts[id] = [{ seq: 1, at: "2026-11-19T00:00:00Z", event: {
      type: "turn_completed", input_tokens: 100, output_tokens: 0, cost_usd: null, duration_ms: null,
    } }];
  }
  const api = new FakeApi(seed);
  await api.teamBudgetSet("custom", 200);
  const events: TeamView[] = [];
  api.on("team-changed", view => events.push(view));
  const changeBudget = (token_budget: number) => api.settingsSet({ team: { ...seed.settings.team, token_budget } });

  await changeBudget(100);
  expect(await api.teamView("following"), "the following team's running worker must sleep").toMatchObject({ paused: true, running: 0 });
  expect(await api.teamView("custom")).toMatchObject({ paused: false, running: 1, token_budget: 200 });
  await changeBudget(250);
  expect(await api.teamView("following")).toMatchObject({ paused: false, running: 0, token_budget: 250 });
  expect(events.map(view => [view.lead_id, view.paused])).toEqual([["following", true], ["following", false]]);
});

// S-TEAM-15
test("fake_team_budget_keeps_deleted_worker_spend", async () => {
  const seed = defaultSeed();
  seed.settings.team.token_budget = 100;
  seed.sessions.push(
    mkSession({ id: "lead", team: { role: "lead" } }),
    mkSession({ id: "worker", team: { role: "worker", lead_id: "lead" } }),
  );
  for (const [id, tokens] of [["lead", 60], ["worker", 40]] as const) {
    seed.transcripts[id] = [{ seq: 1, at: "2026-11-19T00:00:00Z", event: {
      type: "turn_completed", input_tokens: tokens, output_tokens: 0, cost_usd: null, duration_ms: null,
    } }];
  }
  const api = new FakeApi(seed);

  expect(await api.teamView("lead")).toMatchObject({ tokens_used: 100, paused: true });
  await api.sessionDelete("worker", false);
  expect(await api.teamView("lead"), "deleting the worker must keep the team's spend and pause").toMatchObject({
    tokens_used: 100, paused: true,
  });
  await expect(api.sessionDelete("worker", false)).rejects.toThrow("not found");
  expect(await api.teamBudgetSet("lead", 101)).toMatchObject({ tokens_used: 100, paused: false });
  await api.sessionDelete("lead", false);
  api.seed.sessions.push(mkSession({ id: "lead", team: { role: "lead" } }));
  expect(await api.teamView("lead")).toMatchObject({ tokens_used: 60, paused: false });
});
