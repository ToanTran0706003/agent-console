import { act, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { renderWithApi } from "../test/render";
import { PromptLine, usePromptLocation } from "./PromptLine";
import { useHosts } from "../state/hosts";
import { useSessions } from "../state/sessions";
import { setLanguage } from "../i18n";
import promptCss from "./PromptLine.css?raw";

// S-VI-5
test("prompt_line_shows_host_dir_branch", () => {
  const { container } = renderWithApi(<PromptLine host="build-box" dir={"C:\\work\\orders"} branch="demo/orders" right={<button>Context 41%</button>} />);
  const line = container.querySelector(".prompt-line");
  expect(container.querySelector(".prompt-location")).toHaveAccessibleName("build-box · work\\orders · demo/orders");
  expect(line).toContainElement(screen.getByRole("button", { name: "Context 41%" }));
  expect(screen.getByText("work\\orders").closest(".prompt-dir")).toHaveAttribute("title", "C:\\work\\orders");
});

// S-VI-5: folder labels stay short without losing the original path.
test.each([
  ["C:\\Users\\demo\\agent-console-wt\\m20-t08", "agent-console-wt\\m20-t08"],
  ["/home/u/projects/shop", "projects/shop"],
  ["C:\\work", "C:\\work"],
  ["C:\\work\\", "C:\\work"],
  ["/shop/", "/shop"],
  ["/home/u/projects/shop/", "projects/shop"],
  ["C:\\", "C:\\"],
  ["/", "/"],
])("prompt_line_shortens_folder %s", (dir, label) => {
  const { container } = renderWithApi(<PromptLine host="Local" dir={dir} branch={null} />);
  expect(container.querySelector(".prompt-dir")?.textContent).toBe(label);
  expect(container.querySelector(".prompt-dir")).toHaveAttribute("title", dir);
});

// S-VI-5: the shared selector follows host changes and language, including before hosts load.
test("prompt_location_uses_local_label_and_remote_name", async () => {
  setLanguage("en");
  function Location() { return <PromptLine {...usePromptLocation("s-run")} />; }
  const { container, api } = renderWithApi(<Location />);
  await act(async () => { await useSessions.getState().load(api); });
  expect(container.querySelector(".prompt-host")).toHaveTextContent("This computer");
  const localIcon = container.querySelector(".prompt-host svg")?.innerHTML;
  expect(localIcon).toBeTruthy();
  act(() => useHosts.setState({ hosts: [{ id: "ssh:box", kind: "ssh", name: "Build box", target: "box", distro: null, work_root: "/srv", enabled: true }] }));
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, host_id: "ssh:box" }));
  expect(container.querySelector(".prompt-host")).toHaveTextContent("Build box");
  const remoteIcon = container.querySelector(".prompt-host svg")?.innerHTML;
  expect(remoteIcon).toBeTruthy();
  expect(remoteIcon).not.toBe(localIcon);
});

// S-VI-5
test("prompt_line_omits_a_missing_branch", () => {
  const { container } = renderWithApi(<PromptLine host="Local" dir="/orders" branch={null} />);
  expect(container.querySelector(".prompt-location")).toHaveAccessibleName("Local · /orders");
  expect(container.querySelectorAll(".prompt-separator")).toHaveLength(0);
  expect(container.querySelectorAll(".prompt-location svg")).toHaveLength(2);
});

// S-VI-5
test("context_line_shows_icons_in_the_data_font", () => {
  const { container } = renderWithApi(<PromptLine host="Build box" dir="/srv/orders" branch="demo/orders" right={<button>Context 41%</button>} />);
  const location = container.querySelector(".prompt-location")!;
  for (const item of ["host", "dir", "branch"]) {
    expect(location.querySelector(`.prompt-${item} svg[aria-hidden="true"]`)).not.toBeNull();
  }
  expect(location).toHaveAccessibleName("Build box · srv/orders · demo/orders");
  expect(location.textContent).not.toContain("·");
  expect(screen.getByRole("button", { name: "Context 41%" })).toBeInTheDocument();
  expect(promptCss).toMatch(/font:\s*400 12px\/20px var\(--font-data\)/);
  expect(promptCss).toMatch(/\.prompt-location\s*\{[^}]*gap:\s*14px/);
});
