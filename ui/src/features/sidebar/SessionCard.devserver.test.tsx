// S-OPS-11
import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { DevServer } from "../../bindings/DevServer";
import type { Host } from "../../bindings/Host";
import type { Session } from "../../bindings/Session";
import { t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { DetailsPane } from "../details/DetailsPane";
import { HostPanel } from "../hosts/HostPanel";
import { SessionCard } from "./SessionCard";

const ssh: Host = { id: "ssh:build-box", kind: "ssh", name: "Build box", distro: null, enabled: true, target: "build-box", work_root: "/srv/worktrees" };
const server = (hostId: string, port: number, sessionId: string | null, pid: number | null = 4120): DevServer =>
  ({ hostId, port, address: "127.0.0.1", pid, program: null, sessionId });
const opened = (api: FakeApi) => api.calls.filter(c => c.name === "openUrl").map(c => c.args[0]);
const forwards = (api: FakeApi) => api.calls.filter(c => c.name === "portForward").map(c => c.args);

function fake(servers: DevServer[]) {
  const api = new FakeApi();
  api.seed.hosts.push({ ...ssh });
  api.seed.devServers = servers;
  return api;
}

async function card(api: FakeApi, session: Session, layout: "detailed" | "compact") {
  const onOpen = vi.fn();
  const result = renderWithApi(<SessionCard session={session} layout={layout} onOpen={onOpen} onContextMenu={vi.fn()} />, api);
  await act(async () => { await useHosts.getState().load(api); });
  return { ...result, onOpen };
}

// S-OPS-11
test.each([
  ["local", "detailed"], ["wsl:Ubuntu", "detailed"], ["local", "compact"], ["wsl:Ubuntu", "compact"],
] as const)("a dev server of a session on %s shows on its %s card and opens at localhost directly", async (hostId, layout) => {
  const api = fake([server(hostId, 5432, null), server(hostId, 5173, "s-dev"), server(hostId, 8000, "someone-else")]);
  const { user, onOpen } = await card(api, mkSession({ id: "s-dev", host_id: hostId, state: "working" }), layout);
  const text = layout === "compact" ? ":5173" : "Dev server :5173"; // a port is never written 5.173
  const chip = await screen.findByText(text);
  // Only the ports this session owns; the card's name says it for screen readers.
  expect(screen.queryByText(/5432|8000/)).toBeNull();
  expect(screen.getByRole("button", { name: /Dev server :5173/ })).toBeInTheDocument();
  await user.click(chip);
  await waitFor(() => expect(opened(api)).toEqual(["http://localhost:5173"]));
  expect(forwards(api)).toEqual([]);
  expect(onOpen).not.toHaveBeenCalled();
});

// S-OPS-11
test("a dev server on an SSH host opens through its forward", async () => {
  const api = fake([server(ssh.id, 8080, "s-dev", null)]);
  const { user } = await card(api, mkSession({ id: "s-dev", host_id: ssh.id, state: "working" }), "detailed");
  await user.click(await screen.findByText("Dev server :8080"));
  await waitFor(() => expect(opened(api)).toEqual(["http://localhost:49152"]));
  expect(forwards(api)).toEqual([[ssh.id, 8080]]);
});

// S-OPS-11
test("two ports on one card: the lowest, then how many more", async () => {
  const api = fake([server("local", 5173, "s-dev"), server("local", 3000, "s-dev")]);
  await card(api, mkSession({ id: "s-dev", state: "working" }), "detailed");
  expect(await screen.findByText("Dev server :3000 +1")).toBeInTheDocument();
});

// S-OPS-11
test("a port that stops listening leaves the card on the next reading", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  try {
    const api = fake([server("local", 5173, "s-dev")]);
    await card(api, mkSession({ id: "s-dev", state: "working" }), "detailed");
    await screen.findByText("Dev server :5173");
    api.seed.devServers = [];
    await act(async () => { await vi.advanceTimersByTimeAsync(20_000); });
    await waitFor(() => expect(screen.queryByText("Dev server :5173")).toBeNull());
  } finally {
    vi.useRealTimers();
  }
});

// S-OPS-11
test("Details lists the session's dev servers, each with Mở", async () => {
  const api = fake([server(ssh.id, 9000, "s-dev", null), server(ssh.id, 8080, "s-dev", null), server(ssh.id, 7000, null, null)]);
  const { user } = renderWithApi(<DetailsPane sessionId="s-dev" />, api);
  await act(async () => {
    useUi.getState().setDetailsTab("details");
    await useHosts.getState().load(api);
    useSessions.getState().upsert(mkSession({ id: "s-dev", host_id: ssh.id, state: "working" }));
  });
  const row = (await screen.findByText(t("op17.devServer"))).closest(".dt-row") as HTMLElement;
  const buttons = await within(row).findAllByRole("button");
  expect(buttons.map(b => b.getAttribute("aria-label"))).toEqual(["Mở dev server :8080", "Mở dev server :9000"]);
  expect(row).not.toHaveTextContent("7000");
  await user.click(buttons[1]!);
  await waitFor(() => expect(forwards(api)).toEqual([[ssh.id, 9000]]));
  expect(opened(api)).toEqual(["http://localhost:49152"]);
});

// S-OPS-11
test("the host panel's port list names each port's owner", async () => {
  const api = fake([server(ssh.id, 8080, "s-dev"), server(ssh.id, 9000, null, 777), server(ssh.id, 22, null, null)]);
  api.seed.monitorSnapshots = [{ ...api.seed.monitorSnapshots[0]!, host_id: ssh.id, state: "running" }];
  api.seed.hostPorts = [8080, 9000, 22].map(port => ({ port, address: "0.0.0.0", process: null }));
  renderWithApi(<HostPanel hostId={ssh.id} name={ssh.name} onClose={() => {}} />, api);
  await act(async () => {
    await useHosts.getState().load(api);
    useSessions.getState().upsert(mkSession({ id: "s-dev", title: "fix-login", host_id: ssh.id, state: "working" }));
  });
  const dialog = await screen.findByRole("dialog", { name: ssh.name });
  const row = async (port: number) => (await within(dialog).findByRole("button", { name: t("vm22.openPort", { port: String(port) }) })).parentElement!;
  await waitFor(async () => expect(await row(8080)).toHaveTextContent(t("op17.ownedBy", { title: "fix-login" })));
  expect(await row(9000)).toHaveTextContent(t("op17.outsideApp"));
  // No pid: the owner is not known (an SSH host before M14-T11), so nothing is claimed.
  expect(await row(22)).not.toHaveTextContent(t("op17.outsideApp"));
});
