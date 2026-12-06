import { act, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUnsent } from "../../state/unsent";
import { renderWithApi } from "../../test/render";
import { Menu } from "../../ui/Menu";
import { Composer } from "./Composer";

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
  const view = renderWithApi(<Composer sessionId="s-wait" />);
  await act(() => useSessions.getState().load(view.api));
  act(() => useUnsent.getState().set("s-wait", { text: "keep this draft", attachments: [] }));
  await view.user.click(screen.getByRole("button", { name: /^Model:.*reasoning:/ }));
  expect(screen.getByRole("menu", { name: "Model and reasoning" })).toBeInTheDocument();
  view.rerender(<Composer sessionId="s-run" />);
  expect(screen.queryByRole("menu")).toBeNull();
  expect(useUnsent.getState().bySession["s-wait"]?.text).toBe("keep this draft");
  await view.user.click(screen.getByRole("button", { name: /^Model:.*reasoning:/ }));
  await view.user.click(within(screen.getByRole("menu")).getAllByRole("menuitemradio")[0]!);
  expect(view.api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args[0]).toBe("s-run");
});
