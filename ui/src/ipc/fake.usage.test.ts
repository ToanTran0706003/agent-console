import { expect, test } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

test("the seed holds claude 82% and codex 16% on seven_day, each on its provider's default account", async () => {
  const list = await new FakeApi(defaultSeed()).usageList();
  expect(list).toMatchObject([
    { account_id: "system:claude", provider: "claude", window: "seven_day", used_percent: 82 },
    { account_id: "system:codex", provider: "codex", window: "seven_day", used_percent: 16 },
  ]);
  // a reset time still ahead, so the popover has something to show
  for (const s of list) expect(Date.parse(s.resets_at!)).toBeGreaterThan(Date.now());
});

test("usageList is a command that hands out a copy and can fail", async () => {
  const api = new FakeApi();
  const first = await api.usageList();
  first.length = 0;
  expect(await api.usageList()).toHaveLength(2);
  expect(api.calls.map(c => c.name)).toEqual(["usageList", "usageList"]);
  api.failNext("usageList", "database is locked");
  await expect(api.usageList()).rejects.toThrow("database is locked");
});
