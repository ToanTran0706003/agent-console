import { act, screen } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { NavButtons } from "./NavButtons";
import { useMouseNavigation } from "./history";

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; });

async function bar(extra?: JSX.Element) {
  const api = new FakeApi();
  const result = renderWithApi(<><NavButtons />{extra}</>, api);
  off = wireStores(api);
  await useSessions.getState().load(api);
  return { ...result, api };
}
const open = (...ids: string[]) => act(() => { for (const id of ids) useUi.getState().openSession(id); });
const back = () => screen.getByRole("button", { name: /^Quay lại/ });
const forward = () => screen.getByRole("button", { name: /^Tiến tới/ });
const current = () => useUi.getState().currentSessionId;

// S-SH-5: both buttons are disabled at the ends, and each names the session it goes to
test("back_and_forward_buttons_disable_at_the_ends_and_name_the_target", async () => {
  const { user } = await bar();
  expect(back()).toBeDisabled();
  expect(forward()).toBeDisabled();
  open("s-a1", "s-run", "s-perm");
  expect(back()).toBeEnabled();
  expect(back()).toHaveAccessibleName("Quay lại: Tối ưu truy vấn");
  expect(forward()).toBeDisabled();
  await user.click(back());
  expect(current()).toBe("s-run");
  expect(forward()).toHaveAccessibleName("Tiến tới: Đẩy nhánh lên remote");
  await user.click(back());
  expect(current()).toBe("s-a1");
  expect(back()).toBeDisabled();
  await user.click(forward());
  expect(current()).toBe("s-run");
});

// S-SH-5: a tab that was closed and a session that was deleted are not places to go back to
test("back_skips_a_closed_tab_and_a_deleted_session", async () => {
  const { user, api } = await bar();
  open("s-a1", "s-run", "s-perm", "s-wait");
  await act(async () => { await api.sessionDelete("s-run", false); });
  act(() => useUi.getState().closeTab("s-perm"));
  expect(current()).toBe("s-wait");
  expect(back()).toHaveAccessibleName("Quay lại: Sửa lỗi đơn hàng");
  await user.click(back());
  expect(current()).toBe("s-a1");
});

// S-SH-5: the mouse's back and forward buttons do the same, except over a terminal
test("mouse_back_and_forward_navigate_except_over_a_terminal", async () => {
  function Host() {
    useMouseNavigation(true);
    return <div className="term-host"><textarea aria-label="terminal" /></div>;
  }
  await bar(<Host />);
  open("s-a1", "s-run");
  const press = (button: number, target: Element) => {
    const event = new MouseEvent("mouseup", { button, bubbles: true, cancelable: true });
    target.dispatchEvent(event);
    return event;
  };
  expect(press(3, document.body).defaultPrevented).toBe(true);
  expect(current()).toBe("s-a1");
  expect(press(4, document.body).defaultPrevented).toBe(true);
  expect(current()).toBe("s-run");
  expect(press(3, screen.getByLabelText("terminal")).defaultPrevented).toBe(false);
  expect(current()).toBe("s-run");
});
