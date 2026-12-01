import { act, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import { t } from "../../i18n";
import App from "../../app/App";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";

async function ready() {
  const result = renderWithApi(<App />);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  return result;
}

// S-SH-4: the palette closes the open tab through the same flow as ×; an asleep session has nothing to end
test("the_palette_closes_the_open_tab", async () => {
  const { user } = await ready();
  act(() => useUi.getState().openSession("s-sleep"));
  await user.keyboard("{Control>}k{/Control}");
  await user.type(screen.getByRole("combobox"), "dong tab");
  await user.keyboard("{Enter}");
  await waitFor(() => expect(useTabs.getState().tabs).toEqual([]));
  expect(useUi.getState().currentSessionId).toBeNull();
  expect(useUi.getState().paletteOpen).toBe(false);
});

// S-SH-4: with no tab open there is nothing to close, so the action is not offered
test("no_close_action_without_an_open_tab", async () => {
  const { user } = await ready();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(screen.getByRole("combobox"), "dong tab");
  // the Settings row of the same name is found (the key can be bound); the action is not
  expect(screen.queryAllByRole("option").filter(option => option.getAttribute("aria-label")?.includes(`${t("palette.action")} › ${t("palette.closeTab")}`))).toEqual([]);
});
