import { act, screen, waitFor } from "@testing-library/react";
import { useEffect } from "react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { useApi } from "../../ipc/context";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "../Settings";

function Page() {
  const api = useApi();
  useEffect(() => wireStores(api), [api]);
  return <SettingsPage initialSection="projects" />;
}
beforeEach(() => setLanguage("en"));
it("removed_project_not_in_settings", async () => {
  const { api } = renderWithApi(<Page />);
  expect(await screen.findByRole("button", { name: "Project B" })).toBeInTheDocument();
  await act(async () => { await api.projectRemove("b", (await api.projectRemovePreview("b")).token); });
  expect(screen.queryByRole("button", { name: "Project B" })).toBeNull();
});
it("shows_backend_error_inline", async () => {
  const { api, user } = renderWithApi(<Page />);
  // M20-T18: the regex is asked for only under Custom, so the ticket row is a choice first.
  await user.selectOptions(await screen.findByRole("combobox", { name: "Ticket pattern" }), "custom");
  const box = screen.getByRole("textbox", { name: "Regular expression" });
  api.failNext("projectUpdate", "Invalid ticket pattern: unclosed group");
  await user.type(box, "TICKET-(\\d+{Enter}");
  expect(await screen.findByText("Invalid ticket pattern: unclosed group")).toBeInTheDocument();
  expect(api.seed.projects[0]!.config.ticket_pattern).toBeNull();
});
// S-LG-1
it("enabling ledger saves path and default template", async () => {
  const { api, user } = renderWithApi(<Page />);
  await user.click(await screen.findByLabelText("Ledger enabled"));
  const path = screen.getByLabelText("Ledger path");
  await user.clear(path);
  await user.type(path, "docs/LEDGER.md");
  await user.tab();
  await waitFor(() => expect(api.seed.projects[0]!.config.ledger).toEqual({ path: "docs/LEDGER.md", template: api.seed.appInfo.default_ledger_template }));
});
it("hidden projects stay listed and selected removal falls back", async () => {
  const { api, user } = renderWithApi(<Page />);
  await screen.findByRole("button", { name: "Project A" });
  await act(() => api.projectUpdate("b", { hidden: true }));
  await user.click(screen.getByRole("button", { name: "Project B (hidden)" }));
  await act(async () => { await api.projectRemove("b", (await api.projectRemovePreview("b")).token); });
  expect(screen.getByRole("button", { name: "Project A" })).toHaveAttribute("aria-current", "page");
});
// S-LG-1
it("template saves on Enter and reset restores the default", async () => {
  const { api, user } = renderWithApi(<Page />);
  await user.click(await screen.findByRole("button", { name: "Project C" }));
  const template = await screen.findByLabelText("Ledger template");
  await user.clear(template);
  await user.paste("## {ticket}");
  await user.keyboard("{Shift>}{Enter}{/Shift}");
  await user.paste("{title}");
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.projects.find(p => p.id === "c")!.config.ledger!.template).toBe("## {ticket}\n{title}"));
  await user.click(screen.getByRole("button", { name: "Reset to default template" }));
  await waitFor(() => expect(api.seed.projects.find(p => p.id === "c")!.config.ledger!.template).toBe(api.seed.appInfo.default_ledger_template));
});
