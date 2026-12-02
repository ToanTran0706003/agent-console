import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { PROJECT_SWATCHES, projectDisplayColor, projectInk } from "./colors";
import { ProjectRow } from "./ProjectRow";

// The app starts in Vietnamese, like the other sidebar tests. Seed: project A holds a legacy amber, B a legacy blue, C none.
const updates = (api: FakeApi) => api.calls.filter(c => c.name === "projectUpdate");
const NAMES = ["Không màu", ...PROJECT_SWATCHES.map((_, i) => `Màu ${i + 1}`)];

// S-SB-8, M20-T18: "Không màu" first, then the six swatches in hue order; the pressed one follows what is drawn.
test("project_pickers_offer_no_colour_and_six_swatches: the ⋯ menu of a project row", async () => {
  const { api, user } = renderWithApi(<App />);
  await user.click(await screen.findByRole("button", { name: "Tuỳ chọn cho Project A" }));
  const group = screen.getByRole("group", { name: "Màu biểu tượng" });
  expect(within(group).getAllByRole("button").map(b => b.getAttribute("aria-label"))).toEqual(NAMES);
  // Project A stores a legacy amber; the pressed swatch is its nearest new one, and nothing was written.
  expect(within(group).getByRole("button", { name: "Màu 6" })).toHaveAttribute("aria-pressed", "true");
  expect(within(group).getAllByRole("button").filter(b => b.getAttribute("aria-pressed") === "true")).toHaveLength(1);
  expect(api.seed.projects[0]!.color).toBe("#b45309");
  for (const [i, swatch] of PROJECT_SWATCHES.entries()) {
    expect(within(group).getByRole("button", { name: `Màu ${i + 1}` }).style.getPropertyValue("--c"), `swatch ${i + 1}`).toBe(projectInk(swatch));
  }
  await user.click(within(group).getByRole("button", { name: "Màu 3" }));
  expect(updates(api)).toEqual([{ name: "projectUpdate", args: ["a", { color: PROJECT_SWATCHES[2] }] }]);
  await waitFor(() => expect(api.seed.projects[0]!.color).toBe(PROJECT_SWATCHES[2]));
});

// S-SB-8, M20-T18: "Không màu" is a real stored choice, and the project that has none starts with it pressed.
test("choosing Không màu stores an empty string and the monogram loses its tint", async () => {
  const { api, user } = renderWithApi(<App />);
  await user.click(await screen.findByRole("button", { name: "Tuỳ chọn cho Project C" }));
  expect(within(screen.getByRole("group", { name: "Màu biểu tượng" })).getByRole("button", { name: "Không màu" })).toHaveAttribute("aria-pressed", "true");
  await user.keyboard("{Escape}");
  const tile = () => screen.getByRole("button", { name: /^Project B/ }).querySelector(".mono")!;
  expect(tile()).toHaveClass("has-project-color");
  await user.click(screen.getByRole("button", { name: "Tuỳ chọn cho Project B" }));
  await user.click(within(screen.getByRole("group", { name: "Màu biểu tượng" })).getByRole("button", { name: "Không màu" }));
  expect(updates(api).at(-1)).toEqual({ name: "projectUpdate", args: ["b", { color: "" }] });
  await waitFor(() => expect(api.seed.projects[1]!.color).toBe(""));
  await waitFor(() => expect(tile()).not.toHaveClass("has-project-color"));
});

// S-VI-4, M20-T18: every place that draws a project colour goes through projectDisplayColor.
test("every_project_colour_goes_through_the_helper: the row draws the display colour, never the stored one", () => {
  const api = new FakeApi();
  const base = api.seed.projects[0]!;
  const cases: [stored: string, shown: string][] = [
    ["#b45309", "#9c4f80"], ["#2563eb", "#6f56b3"], [PROJECT_SWATCHES[2]!, PROJECT_SWATCHES[2]!],
    ["#123456", projectDisplayColor("#123456")], ["", ""], ["not a colour", ""],
  ];
  renderWithApi(<>{cases.map(([stored], i) => <ProjectRow key={i} project={{ ...base, id: `case-${i}`, name: `Case ${i}`, color: stored }} />)}</>, api);
  for (const [i, [stored, shown]] of cases.entries()) {
    const tile = screen.getByRole("button", { name: new RegExp(`^Case ${i}`) }).querySelector<HTMLElement>(".mono")!;
    expect(tile.style.getPropertyValue("--project-color"), `case ${i} ${JSON.stringify(stored)}`).toBe(projectInk(shown));
    expect(tile.classList.contains("has-project-color"), `case ${i}`).toBe(shown !== "");
    if (stored && stored !== shown) expect(tile.getAttribute("style") ?? "", `case ${i}`).not.toContain(stored);
  }
  expect(PROJECT_SWATCHES).toContain(projectDisplayColor("#123456"));
});

// S-VI-12, M20-T18: no silent migration; an old colour stays stored until the user chooses one.
test("project_colour_is_never_written_on_render: legacy colours stay stored, and the seed has one project with none", async () => {
  const { api } = renderWithApi(<App />);
  await screen.findByRole("button", { name: /^Project A/ });
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 60)); });
  expect(updates(api)).toEqual([]);
  expect(api.seed.projects.map(p => p.color)).toEqual(["#b45309", "#2563eb", ""]);
});
