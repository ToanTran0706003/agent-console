import { act, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUnsent } from "../../state/unsent";
import { renderWithApi } from "../../test/render";
import { Menu } from "../../ui/Menu";
import { Composer } from "../../next/Composer";

test("radio icons retain the check slot without moving check-only or icon-only rows", () => {
  renderWithApi(<Menu label="Options" onClose={() => {}} items={[
    { kind: "item", label: "Checked only", checked: true, onSelect() {} },
    { kind: "item", label: "Icon only", icon: "plus", onSelect() {} },
    { kind: "item", label: "Both", checked: false, icon: "plus", onSelect() {} },
  ]} />);
  const checked = screen.getByRole("menuitemradio", { name: "Checked only" });
  expect(checked.children[0]).toHaveClass("ck");
  expect(checked.querySelectorAll("svg")).toHaveLength(1);
  const icon = screen.getByRole("menuitem", { name: "Icon only" });
  expect(icon.children[0]?.tagName.toLowerCase()).toBe("svg");
  expect(icon.querySelector(".ck")).toBeNull();
  const both = screen.getByRole("menuitemradio", { name: "Both" });
  expect(both.children[0]).toHaveClass("ck");
  expect(both.children[1]?.tagName.toLowerCase()).toBe("svg");
  expect(both).toHaveAttribute("aria-checked", "false");
});

test("session switching closes settings and cannot save a previous session catalog", async () => {
  setLanguage("en");
  const api = new FakeApi();
  // S-MD-1: rows come only from a catalog; the menu has no Default row of its own.
  api.seed.modelsBySession = { "s-run": [{ value: "m", display_name: "M", supported_efforts: [], default_effort: null, is_default: true }] };
  const view = renderWithApi(<Composer sessionId="s-wait" />, api);
  await act(() => useSessions.getState().load(view.api));
  act(() => useUnsent.getState().set("s-wait", { text: "keep this draft", attachments: [] }));
  await view.user.click(screen.getByRole("button", { name: /^Model:/ }));
  expect(screen.getByRole("dialog", { name: "Model and reasoning" })).toBeInTheDocument();
  view.rerender(<Composer sessionId="s-run" />);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(useUnsent.getState().bySession["s-wait"]?.text).toBe("keep this draft");
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, model: "older" }));
  await view.user.click(await screen.findByRole("button", { name: /^Model:/ }));
  await view.user.click(within(screen.getByRole("listbox")).getAllByRole("option")[0]!);
  expect(view.api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args[0]).toBe("s-run");
});
