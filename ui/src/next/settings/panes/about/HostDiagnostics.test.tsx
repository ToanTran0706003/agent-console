import { screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { AboutSection } from ".";

test("host diagnostics show counts without terminal contents", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.ptyList = async () => [{ id: "local", pid: 1, title: "private command", started_at: "", hosted: true, unjobbed: true, history_error: true }];
  renderWithApi(<AboutSection visible={() => true} />, api);
  expect(await screen.findByText("Terminals without a process job: 1")).toBeVisible();
  expect(screen.getByText("Terminal history errors: 1")).toBeVisible();
  expect(screen.queryByText("private command")).toBeNull();
});

test("host diagnostics show unknown when list fails", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.failNext("ptyList", "unavailable");
  renderWithApi(<AboutSection visible={() => true} />, api);
  expect(await screen.findByText("Terminal host status unavailable")).toBeVisible();
});
