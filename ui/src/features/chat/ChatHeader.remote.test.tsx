// S-VM-11: reconnect is explicit, repeat clicks are gated, failure allows retry.
import { act, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { ChatHeader } from "./ChatHeader";

test("disconnected header stays offline until reconnect and permits retry after failure", async () => {
  setLanguage("en");
  const api = new FakeApi();
  let reject!: (error: Error) => void;
  const reconnect = vi.spyOn(api, "sessionReconnect").mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; })).mockResolvedValue(undefined);
  const { user } = renderWithApi(<ChatHeader session={mkSession({ host_id: "ssh:box", mode: "terminal", state: "disconnected" })} />, api);
  act(() => useHosts.setState({ hosts: [{ id: "ssh:box", kind: "ssh", name: "Build", target: "box", distro: null, work_root: "/srv/worktrees", enabled: true }] }));
  expect(screen.getByText("Build")).toHaveAttribute("title", "ssh:box");
  expect(reconnect).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Reconnect" }));
  expect(screen.getByRole("button", { name: "Connecting…" })).toBeDisabled();
  expect(reconnect).toHaveBeenCalledTimes(1);
  await act(async () => reject(new Error("Connection unavailable")));
  await user.click(await screen.findByRole("button", { name: "Reconnect" }));
  await waitFor(() => expect(reconnect).toHaveBeenCalledTimes(2));
});

test("a pending reconnect does not disable another session", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const reconnect = vi.spyOn(api, "sessionReconnect").mockImplementation(() => new Promise(() => {}));
  const first = mkSession({ id: "first", host_id: "ssh:box", mode: "terminal", state: "disconnected" });
  const { user, rerender } = renderWithApi(<ChatHeader session={first} />, api);
  act(() => useHosts.setState({ hosts: [{ id: "ssh:box", kind: "ssh", name: "Build", target: "box", distro: null, work_root: "/srv/worktrees", enabled: true }] }));
  await user.click(screen.getByRole("button", { name: "Reconnect" }));
  rerender(<ChatHeader session={{ ...first, id: "second" }} />);
  expect(screen.getByRole("button", { name: "Reconnect" })).toBeEnabled();
  await user.click(screen.getByRole("button", { name: "Reconnect" }));
  expect(reconnect.mock.calls.map(call => call[0])).toEqual(["first", "second"]);
  rerender(<ChatHeader session={first} />);
  expect(screen.getByRole("button", { name: "Connecting…" })).toBeDisabled();
});
