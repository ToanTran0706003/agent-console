import { screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { renderWithApi } from "../test/render";
import { PromptLine } from "./PromptLine";

// S-VI-5
test("prompt_line_shows_host_dir_branch", () => {
  const { container } = renderWithApi(<PromptLine host="build-box" dir={"C:\\work\\orders"} branch="demo/orders" right={<button>Context 41%</button>} />);
  const line = container.querySelector(".prompt-line");
  expect(line).toHaveTextContent("build-box · C:\\work\\orders · demo/orders");
  expect(line).toContainElement(screen.getByRole("button", { name: "Context 41%" }));
  expect(screen.getByText("C:\\work\\orders")).toHaveAttribute("title", "C:\\work\\orders");
});

// S-VI-5
test("prompt_line_omits_a_missing_branch", () => {
  const { container } = renderWithApi(<PromptLine host="Local" dir="/orders" branch={null} />);
  expect(container.querySelector(".prompt-line")).toHaveTextContent("Local · /orders");
  expect(container.querySelectorAll(".prompt-separator")).toHaveLength(1);
});
