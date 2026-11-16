import { screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { currentApi, useApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { resetters } from "../state/registry";
import { renderWithApi } from "./render";

function Probe() {
  return <div>{useApi() === currentApi() ? "component and stores share the api" : "different apis"}</div>;
}

test("renderWithApi hands the same api to components and to stores", () => {
  const api = new FakeApi();
  const view = renderWithApi(<Probe />, api);
  expect(view.api).toBe(api);
  expect(currentApi()).toBe(api);
  expect(screen.getByText("component and stores share the api")).toBeInTheDocument();
});

test("renderWithApi runs every registered store reset before rendering", () => {
  const seen: string[] = [];
  const reset = () => seen.push("reset");
  resetters.push(reset);
  try {
    renderWithApi(<Probe />);
    expect(seen).toEqual(["reset"]);
  } finally {
    resetters.splice(resetters.indexOf(reset), 1);
  }
});

test("rerender keeps the api", () => {
  const api = new FakeApi();
  const view = renderWithApi(<Probe />, api);
  view.rerender(<Probe />);
  expect(screen.getByText("component and stores share the api")).toBeInTheDocument();
});
