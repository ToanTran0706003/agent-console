import { act, fireEvent, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { Composer } from "./Composer";

beforeEach(() => setLanguage("en"));
async function composer(id = "s-run") {
  const view = renderWithApi(<Composer sessionId={id} />);
  await act(async () => {
    await Promise.all([useHosts.getState().load(view.api), useSessions.getState().load(view.api)]);
    useSettings.getState().set(await view.api.settingsGet());
  });
  return view;
}

// S-CH-8, S-VI-9
test("key_hints_only_while_typing", async () => {
  const { container } = await composer();
  expect(container.querySelector(".composer > .cstate")).toBeNull();
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "next message" } });
  expect(container.querySelector(".composer > .cstate")).toHaveTextContent(/Enter/);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "" } });
  expect(container.querySelector(".composer > .cstate")).toBeNull();
});

// S-VI-5, S-CH-8
test("state_message_in_the_prompt_line", async () => {
  const { container } = await composer("s-perm");
  expect(container.querySelector(".prompt-line")).toHaveTextContent(/Answer the request above/);
  expect(container.querySelector(".composer > .cstate")).toBeNull();
});
