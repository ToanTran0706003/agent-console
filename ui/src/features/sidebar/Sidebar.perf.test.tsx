import { act } from "@testing-library/react";
import { isValidElement, useEffect } from "react";
import { expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { Sidebar, countChildren } from "./Sidebar";

const cardRendered = vi.hoisted(() => vi.fn<(id: string) => void>());

vi.mock("../../ui/Tooltip", async importOriginal => {
  const { Tooltip } = await importOriginal<typeof import("../../ui/Tooltip")>();
  return {
    Tooltip: (props: Parameters<typeof Tooltip>[0]) => {
      if (isValidElement<{ "data-session-id"?: string }>(props.children)) {
        const id = props.children.props["data-session-id"];
        if (id) cardRendered(id);
      }
      return <Tooltip {...props} />;
    },
  };
});

async function renderSidebar(api = new FakeApi()) {
  const settings = await api.settingsGet();
  function WiredSidebar() {
    useEffect(() => wireStores(api), []);
    return <Sidebar />;
  }
  renderWithApi(<WiredSidebar />, api);
  await act(async () => {
    useSettings.getState().set(settings);
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
    useUi.getState().toggleProject("a");
  });
  return api;
}

// S-GL-14
test("unrelated_card_does_not_rerender", async () => {
  const api = new FakeApi();
  const lead = api.seed.sessions.find(s => s.id === "s-run")!;
  lead.team = { role: "lead" };
  const changed = api.seed.sessions.find(s => s.id === "s-a2")!;
  cardRendered.mockClear();
  await renderSidebar(api);
  expect(cardRendered).toHaveBeenCalledWith(lead.id);
  expect(cardRendered).toHaveBeenCalledWith(changed.id);

  cardRendered.mockClear();
  await act(async () => { await api.sessionUpdate(changed.id, { title: "Renamed session" }); });
  expect(cardRendered).toHaveBeenCalledWith(changed.id);
  expect(cardRendered).not.toHaveBeenCalledWith(lead.id);
});

// S-GL-14
test("child_count_map_matches_filter", () => {
  const seed = new FakeApi().seed.sessions[0]!;
  const list: Session[] = [
    { ...seed, id: "parent", parent_id: null },
    { ...seed, id: "child", parent_id: "parent" },
    { ...seed, id: "sibling", parent_id: "parent" },
    { ...seed, id: "grandchild", parent_id: "child" },
    { ...seed, id: "orphan", parent_id: "absent" },
    { ...seed, id: "lead", parent_id: null, team: { role: "lead" } },
    { ...seed, id: "worker", parent_id: null, team: { role: "worker", lead_id: "lead" } },
  ];
  for (const group of [list, list.filter(s => s.id !== "sibling")]) {
    const counts = countChildren(group);
    for (const id of [...group.map(s => s.id), "absent"]) {
      expect(counts.get(id) ?? 0, id).toBe(group.filter(s => s.parent_id === id).length);
    }
  }
});

// S-GL-14
test("zoom_change_does_not_probe_versions", async () => {
  const api = await renderSidebar();
  const probes = () => api.calls.filter(call => call.name === "healthCheck");
  expect(probes()).toHaveLength(1);
  await act(async () => { await api.settingsSet({ ui_scale: 125 }); });
  expect(probes()).toHaveLength(1);
});

// S-GL-14
test("claude_path_change_probes_once", async () => {
  const api = await renderSidebar();
  const probes = () => api.calls.filter(call => call.name === "healthCheck");
  expect(probes()).toHaveLength(1);
  const claude_path = "C:/fake-tools/claude.exe";
  await act(async () => { await api.settingsSet({ claude_path }); });
  expect(probes()).toHaveLength(2);
  await act(async () => { await api.settingsSet({ claude_path }); });
  expect(probes()).toHaveLength(2);
});

// S-GL-14: a failed first probe does not stop the next path change from probing again, once.
test("codex_path_change_after_a_failed_probe_probes_once", async () => {
  const api = new FakeApi();
  api.failNext("healthCheck", "[io] probe failed");
  await renderSidebar(api);
  const probes = () => api.calls.filter(call => call.name === "healthCheck");
  expect(probes()).toHaveLength(1);
  await act(async () => { await api.settingsSet({ codex_path: "C:/fake-tools/codex.exe" }); });
  expect(probes()).toHaveLength(2);
});
