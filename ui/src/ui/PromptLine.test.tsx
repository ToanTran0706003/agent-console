import { act, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { renderWithApi } from "../test/render";
import { PromptLine, usePromptLocation } from "./PromptLine";
import { useHosts } from "../state/hosts";
import { useSessions } from "../state/sessions";
import { setLanguage } from "../i18n";

// S-VI-5
test("prompt_line_shows_host_dir_branch", () => {
  const { container } = renderWithApi(<PromptLine host="build-box" dir={"C:\\work\\orders"} branch="demo/orders" right={<button>Context 41%</button>} />);
  const line = container.querySelector(".prompt-line");
  expect(line).toHaveTextContent("build-box · work\\orders · demo/orders");
  expect(line).toContainElement(screen.getByRole("button", { name: "Context 41%" }));
  expect(screen.getByText("work\\orders")).toHaveAttribute("title", "C:\\work\\orders");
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
  act(() => useHosts.setState({ hosts: [{ id: "ssh:box", kind: "ssh", name: "Build box", target: "box", distro: null, work_root: "/srv", enabled: true }] }));
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, host_id: "ssh:box" }));
  expect(container.querySelector(".prompt-host")).toHaveTextContent("Build box");
});

// S-VI-5
test("prompt_line_omits_a_missing_branch", () => {
  const { container } = renderWithApi(<PromptLine host="Local" dir="/orders" branch={null} />);
  expect(container.querySelector(".prompt-line")).toHaveTextContent("Local · /orders");
  expect(container.querySelectorAll(".prompt-separator")).toHaveLength(1);
});
