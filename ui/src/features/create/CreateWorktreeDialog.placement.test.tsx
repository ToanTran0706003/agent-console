// S-OPS-9
import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { HostChoice } from "../../bindings/HostChoice";
import { t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

const sshId = "ssh:build-box";
const choice = (hostId: string, partial: Partial<HostChoice> = {}): HostChoice =>
  ({ hostId, cpuPct: 20, freeRamMb: 8192, freeDiskGb: 100, blocked: null, suggested: false, ...partial });

function fake(mode: "terminal" | "chat" = "terminal") {
  const api = new FakeApi();
  api.seed.hosts.push({ id: sshId, kind: "ssh", name: "Build box", distro: null, enabled: true, target: "build-box", work_root: "/srv/worktrees" });
  api.seed.settings.default_mode = mode;
  api.seed.placement = [
    choice("local", { cpuPct: 71, freeRamMb: 2048, freeDiskGb: 40 }),
    choice("wsl:Ubuntu", { cpuPct: 8, freeRamMb: 6144, freeDiskGb: 80.5, suggested: true }),
    choice(sshId, { cpuPct: null, freeRamMb: null, freeDiskGb: null, blocked: "no_reading" }),
  ];
  return api;
}

async function open(api: FakeApi) {
  const result = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate({ projectId: "a" });
  });
  return result;
}

const picker = () => screen.getByLabelText(t("create.runOn")) as HTMLSelectElement;
const loads = () => screen.getByRole("list", { name: t("op17.loads") });
const row = (name: string) => within(loads()).getByText(name).closest("li") as HTMLElement;

// S-OPS-9
test("each host's load shows and one host is suggested, but the selection stays until Dùng máy này", async () => {
  const api = fake();
  const { user } = await open(api);
  await waitFor(() => expect(within(loads()).getByText(t("op17.suggested"))).toBeInTheDocument());
  expect(api.calls).toContainEqual({ name: "placementSuggest", args: ["claude", "a-api"] });
  const ubuntu = row("Ubuntu");
  expect(ubuntu).toHaveTextContent(t("op17.suggested"));
  expect(ubuntu).toHaveTextContent(t("op17.cpu", { n: 8 }));
  expect(ubuntu).toHaveTextContent(t("op17.ram", { ram: t("vm10.gb", { value: "6,0" }) }));
  expect(ubuntu).toHaveTextContent(t("op17.disk", { gb: "80,5" }));
  expect(row(t("host.local"))).toHaveTextContent(t("op17.cpu", { n: 71 }));
  expect(row(t("host.local"))).not.toHaveTextContent(t("op17.suggested"));
  expect(row("Build box")).toHaveTextContent(t("op17.noReading"));
  expect(row("Build box")).not.toHaveTextContent("CPU");
  // Never by itself: the selection is still this computer after the suggestion came.
  expect(picker().value).toBe("local");
  await user.click(within(ubuntu).getByRole("button", { name: t("op17.useThis") }));
  expect(picker().value).toBe("wsl:Ubuntu");
  expect(within(row("Ubuntu")).queryByRole("button", { name: t("op17.useThis") })).toBeNull();
  expect(row("Ubuntu")).toHaveAttribute("aria-current", "true");
});

// S-OPS-9
test("a later reading that suggests another host does not change the selection", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  try {
    const api = fake();
    await open(api);
    await waitFor(() => expect(row("Ubuntu")).toHaveTextContent(t("op17.suggested")));
    api.seed.placement = [choice("local", { suggested: true }), choice("wsl:Ubuntu"), choice(sshId)];
    await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
    await waitFor(() => expect(row(t("host.local"))).toHaveTextContent(t("op17.suggested")));
    expect(row("Ubuntu")).not.toHaveTextContent(t("op17.suggested"));
    expect(picker().value).toBe("local");
  } finally {
    vi.useRealTimers();
  }
});

// S-OPS-9
test("while open, the dialog watches the remote hosts it lists", async () => {
  const api = fake();
  const { unmount } = await open(api);
  await waitFor(() => {
    const watched = api.calls.filter(c => c.name === "monitorWatch").map(c => c.args[0]);
    expect(new Set(watched)).toEqual(new Set(["wsl:Ubuntu", sshId]));
  });
  unmount();
});

// S-OPS-9
test("a blocked host says why it is not suggested", async () => {
  const api = fake();
  api.seed.placement = [choice("local", { suggested: true }), choice("wsl:Ubuntu", { blocked: "held" }), choice(sshId, { blocked: "no_repo_mapping" })];
  await open(api);
  await waitFor(() => expect(row("Ubuntu")).toHaveTextContent(t("op17.block.held")));
  expect(row("Build box")).toHaveTextContent(t("op17.block.no_repo_mapping"));
});

// S-OPS-9
test("a Chat session runs on this computer only: no load list", async () => {
  const api = fake("chat");
  await open(api);
  await screen.findByLabelText(t("create.runOn"));
  expect(screen.queryByRole("list", { name: t("op17.loads") })).toBeNull();
  expect(api.calls.some(c => c.name === "placementSuggest")).toBe(false);
});
