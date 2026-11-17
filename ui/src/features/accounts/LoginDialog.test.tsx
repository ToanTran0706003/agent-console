import { act, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { LoginDialog } from "./LoginDialog";

// vi.mock is hoisted above every import and const, so the mock object must be created with vi.hoisted.
const term = vi.hoisted(() => ({
  open: vi.fn(),
  write: vi.fn(),
  dispose: vi.fn(),
  loadAddon: vi.fn(),
  onData: vi.fn(),
  onSelectionChange: vi.fn(),
  getSelection: vi.fn(() => ""),
  attachCustomKeyEventHandler: vi.fn(),
  focus: vi.fn(),
  cols: 100,
  rows: 20,
}));
const fit = vi.hoisted(() => ({ fit: vi.fn() }));
vi.mock("@xterm/xterm", () => ({
  Terminal: vi.fn(function () {
    return term;
  }),
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: vi.fn(function () {
    return fit;
  }),
}));

const DIR = "C:\\fake\\accounts\\claude-1";
const person = { state: "logged_in", method: "account", email: "bob@example.com", plan: "pro" } as const;

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  setLanguage("en");
});

/** What the dialog's owner does: the dialog is gone once it has been closed. */
function Host(props: Partial<Parameters<typeof LoginDialog>[0]> & { onClosed: () => void }) {
  const [shown, setShown] = useState(true);
  const { onClosed, ...rest } = props;
  return shown ? <LoginDialog provider="claude" configDir={DIR} label="Work" {...rest} onClose={() => { onClosed(); setShown(false); }} /> : null;
}

/** The dialog on a fresh fake; `setup` prepares the fake before anything is rendered. */
const open = (props: Partial<Parameters<typeof LoginDialog>[0]> = {}, setup?: (api: FakeApi) => void) => {
  const onClose = vi.fn();
  const api = new FakeApi();
  setup?.(api);
  const r = renderWithApi(<Host {...props} onClosed={onClose} />, api);
  return { ...r, onClose };
};
const calls = (api: { calls: { name: string; args: unknown[] }[] }, name: string) => api.calls.filter(c => c.name === name);

// S-AC-7
test("the dialog starts the CLI's own sign-in for its login folder in a terminal and shows what it prints", async () => {
  const { api } = open();
  const dialog = await screen.findByRole("dialog", { name: "Log in to Work" });
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(1));
  // the folder, then the size of the terminal (the sign-in is made for it)
  expect(calls(api, "loginOpen")[0]!.args).toEqual(["claude", DIR, 100, 20]);
  await waitFor(() => expect(term.write).toHaveBeenCalledWith(expect.stringContaining("fake sign-in for claude")));
  expect(within(dialog).getByText(/Waiting for the sign-in/)).toBeInTheDocument();
  expect(within(dialog).getByRole("button", { name: "Cancel sign-in" })).toBeInTheDocument();
  expect(term.focus).toHaveBeenCalled();
});

// S-AC-7
test("the default login of a provider is signed in with no folder at all", async () => {
  const { api } = open({ configDir: null, label: "Codex", provider: "codex" });
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(1));
  expect(calls(api, "loginOpen")[0]!.args.slice(0, 2)).toEqual(["codex", null]);
});

// S-AC-7
test("what is typed or pasted reaches the sign-in", async () => {
  const { api } = open();
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(1));
  await waitFor(() => expect(term.onData).toHaveBeenCalled());
  const typed = term.onData.mock.calls[0]![0] as (data: string) => void;
  await act(async () => typed("abc123\r"));
  expect(calls(api, "loginWrite")).toEqual([{ name: "loginWrite", args: ["login-1", "abc123\r"] }]);
  // Ctrl+V is the browser's paste, not xterm's own key
  const keys = term.attachCustomKeyEventHandler.mock.calls[0]![0] as (e: object) => boolean;
  expect(keys({ type: "keydown", ctrlKey: true, key: "v" })).toBe(false);
  expect(keys({ type: "keydown", ctrlKey: false, key: "v" })).toBe(true);
});

// S-AC-7, S-AC-10
test("when the sign-in works the dialog reads the status again and says who is logged in", async () => {
  const { api, user, onClose } = open();
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(1));
  act(() => api.finishLogin({ as: person }));
  expect(await screen.findByText("Logged in as bob@example.com · Pro")).toBeInTheDocument();
  expect(calls(api, "authStatus").at(-1)!.args).toEqual(["claude", DIR]);
  // it is over: nothing to cancel, and nothing for the dialog to close on the way out
  expect(screen.queryByRole("button", { name: "Cancel sign-in" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Done" }));
  expect(onClose).toHaveBeenCalledTimes(1);
  expect(calls(api, "loginClose")).toHaveLength(0);
});

// S-AC-7
test("a sign-in that ends without a login says so, and can be tried again", async () => {
  const { api, user } = open();
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(1));
  act(() => api.finishLogin({ code: 1 }));
  expect(await screen.findByText("The sign-in ended with code 1.")).toBeInTheDocument();
  expect(await screen.findByText("Not logged in")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(2));
  expect(screen.getByText(/Waiting for the sign-in/)).toBeInTheDocument();
  expect(screen.queryByText("The sign-in ended with code 1.")).toBeNull();
});

// S-AC-7
test("cancelling ends the sign-in and reads the status, so a login that did happen is not missed", async () => {
  const { api, user, onClose } = open();
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(1));
  await user.click(screen.getByRole("button", { name: "Cancel sign-in" }));
  expect(onClose).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(calls(api, "loginClose")).toEqual([{ name: "loginClose", args: ["login-1"] }]));
  expect(calls(api, "authStatus")).toHaveLength(1);
});

// S-AC-7
test("Esc cancels as the button does", async () => {
  const { api, user, onClose } = open();
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(1));
  await user.keyboard("{Escape}");
  expect(onClose).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(calls(api, "loginClose")).toHaveLength(1));
});

// S-AC-7
test("a sign-in that cannot start says why and can be tried again", async () => {
  const { api, user } = open({}, a => a.failNext("loginOpen", "claude is not installed"));
  expect(await screen.findByRole("alert")).toHaveTextContent("claude is not installed");
  expect(screen.queryByRole("button", { name: "Cancel sign-in" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(calls(api, "loginOpen")).toHaveLength(2));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByRole("button", { name: "Cancel sign-in" })).toBeInTheDocument();
});

// S-AC-7
test("an end that arrives before the sign-in's id does is not lost", async () => {
  open({}, api => {
    const original = api.loginOpen.bind(api);
    api.loginOpen = async (...args: Parameters<typeof original>) => {
      const id = await original(...args);
      api.finishLogin({ id, code: 2 }); // the CLI died at once: the event comes before the command returns
      return id;
    };
  });
  expect(await screen.findByText("The sign-in ended with code 2.")).toBeInTheDocument();
});
