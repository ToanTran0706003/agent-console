import { expect, it } from "vitest";
import en from "./g2.en";
import vi from "./g2.vi";

// S-VI-8, S-VI-9: both root fields share this compact hint; the description retains the location detail.
it("uses a short English root placeholder and keeps the repository location in its help", () => {
  expect(en["settings.g2.defaultRoot"]).toBe("Default: .worktrees");
  expect(en["settings.g2.rootDescription"]).toContain("beside the repository in .worktrees");
});

it("keeps the Vietnamese root hint unchanged", () => {
  expect(vi["settings.g2.defaultRoot"]).toBe("Mặc định: .worktrees cạnh repo");
});

