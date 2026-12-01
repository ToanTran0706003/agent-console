import { expect, test } from "vitest";
import { FakeApi } from "./fake";
// S-VI-17
 test("fonts_installed_fake_returns_seed_and_fails_on_demand", async () => {
  const api = new FakeApi();
  const list = await api.fontsInstalled();
  expect(list).toEqual(api.seed.fonts);
  expect(api.calls.at(-1)).toEqual({ name: "fontsInstalled", args: [] });
  expect(list).toContainEqual({ family: "Lucida Console", monospace: true, vietnamese: false });
  expect(list).toContainEqual({ family: "Consolas", monospace: true, vietnamese: true });
  list[0]!.family = "Mutated copy";
  expect(api.seed.fonts[0]!.family).not.toBe("Mutated copy");
  api.failNext("fontsInstalled", "Font read refused");
  await expect(api.fontsInstalled()).rejects.toThrow("Font read refused");
  expect(await api.fontsInstalled()).toEqual(api.seed.fonts);
 });