import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { StatusBar } from "./StatusBar";

// S-SE-8
it("honours provider visibility live and closes an open chip when it is hidden", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  await user.click(await screen.findByRole("button", { name: /Claude/ }));
  await screen.findByRole("menu");
  act(() => useSettings.getState().set({ ...api.seed.settings, statusbar: { ...api.seed.settings.statusbar, usage_display: "used", show_claude: false, show_codex: true } }));
  expect(screen.queryByRole("button", { name: /Claude/ })).toBeNull();
  expect(screen.queryByRole("menu")).toBeNull();
  expect(screen.getByRole("button", { name: /Codex/ })).toBeInTheDocument();
  act(() => useSettings.getState().set({ ...api.seed.settings, statusbar: { ...api.seed.settings.statusbar, usage_display: "used", show_claude: true, show_codex: false } }));
  expect(screen.getByRole("button", { name: /Claude/ })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Codex/ })).toBeNull();
});

// S-SE-8
it("shows remaining percent consistently in chips, popover text, aria and progress, keeping usage severity", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  const chip = await screen.findByRole("button", { name: /Claude/ });
  await waitFor(() => expect(chip).toHaveTextContent("82%"));
  act(() => useSettings.getState().set({ ...api.seed.settings, statusbar: { ...api.seed.settings.statusbar, usage_display: "remaining" } }));
  expect(chip).toHaveTextContent("18%");
  expect(chip).toHaveAccessibleName(/18%/);
  expect(chip).toHaveClass("warn");
  expect(screen.getByRole("button", { name: /Codex/ })).toHaveTextContent("84%");
  await user.click(chip);
  const menu = await screen.findByRole("menu");
  expect(await within(menu).findByText("18%")).toBeInTheDocument();
  const progress = within(menu).getByRole("progressbar");
  expect(progress).toHaveAttribute("aria-valuenow", "18");
  expect(progress).toHaveAccessibleName(/18%/);
  expect(progress.querySelector("i")).toHaveStyle({ width: "18%" });
  expect(progress.querySelector("i")).toHaveClass("warn");
  act(() => useSettings.getState().set(api.seed.settings));
  expect(chip).toHaveTextContent("82%");
  expect(within(menu).getByText("82%")).toBeInTheDocument();
});
