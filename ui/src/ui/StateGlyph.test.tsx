import { act, render, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import type { Session } from "../bindings/Session";
import { ChatHeader } from "../features/chat/ChatHeader";
import { GridPane } from "../features/grid/GridPane";
import { NeedsQueue } from "../features/needs/NeedsQueue";
import { Palette } from "../features/palette/Palette";
import { SessionCard } from "../features/sidebar/SessionCard";
import type { StatusVisual } from "../features/sidebar/status";
import { t } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { useTeam } from "../state/team";
import { useUi } from "../state/ui";
import { mkSession, mkSpawn } from "../test/factories";
import { renderWithApi } from "../test/render";
import { StateGlyph } from "./StateGlyph";
import css from "./StateGlyph.css?raw";

const visuals: StatusVisual[] = ["work", "attention", "fail", "done", "idle"];
const states: [Session["state"], boolean, StatusVisual][] = [
  ["working", false, "work"], ["needs_permission", false, "attention"],
  ["waiting_input", true, "attention"], ["disconnected", false, "attention"],
  ["error", false, "fail"], ["done", false, "done"], ["waiting_input", false, "idle"],
  ["starting", false, "idle"], ["sleeping", false, "idle"], ["exited", false, "idle"],
];

// S-VI-2: distinct geometry must convey the state without colour.
test("each_visual_has_its_own_shape", () => {
  const { container } = render(<>{visuals.map(visual => <StateGlyph key={visual} visual={visual} />)}</>);
  const glyphs = [...container.querySelectorAll("svg")];
  expect(glyphs.map(g => g.getAttribute("data-visual"))).toEqual(visuals);
  expect(new Set(glyphs.map(g => g.innerHTML)).size).toBe(5);
  const [work, attention, fail, done, idle] = glyphs;
  expect(work?.querySelector("path")?.getAttribute("d")).toBe("M6 1.5a4.5 4.5 0 1 1-4.5 4.5");
  expect(attention?.querySelector("path")?.getAttribute("d")).toBe("M6 1 11 6 6 11 1 6Z");
  expect(fail?.querySelector("path")?.getAttribute("d")).toBe("m2 2 8 8m0-8-8 8");
  expect(done?.querySelector("path")?.getAttribute("d")).toBe("m1.5 6 3 3 6-6");
  expect(idle?.querySelector("circle")).toHaveAttribute("r", "4.5");
  expect(idle?.querySelector("circle")).toHaveAttribute("vector-effect", "non-scaling-stroke");
  expect(idle).toHaveAttribute("stroke-width", "1.5");
});

// S-GL-7: external text hides the duplicate glyph; an isolated glyph has its caller's translated label.
test("glyph_accessibility_and_size", () => {
  const { container, rerender } = render(<StateGlyph visual="attention" />);
  expect(container.firstChild).toHaveAttribute("aria-hidden", "true");
  expect(container.firstChild).toHaveAttribute("width", "10");
  rerender(<StateGlyph visual="fail" size={12} label={t("state.error")} />);
  expect(screen.getByRole("img", { name: t("state.error") })).toHaveAttribute("height", "12");
  expect(screen.getByRole("img")).not.toHaveAttribute("aria-hidden");
});

// S-VI-2: disabling animation leaves the same open arc, rather than a different state shape.
test("spinner_is_still_under_reduced_motion", () => {
  expect(css).toMatch(/\.state-glyph\[data-visual="work"\][^{]*\{[^}]*animation:/);
  expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)\s*\{\s*\.state-glyph\[data-visual="work"\]\s*\{\s*animation: none;/);
  expect(css).not.toMatch(/border(?:-color)?:/);
});

// S-VI-2: SVG geometry uses currentColor and keeps the browser's system-ink remapping.
test("glyph_keeps_shape_in_forced_colours", () => {
  const { container } = render(<>{visuals.map(visual => <StateGlyph key={visual} visual={visual} />)}</>);
  for (const svg of container.querySelectorAll("svg")) {
    expect(svg).toHaveAttribute("stroke", "currentColor");
    expect(svg.querySelector("path, circle")).not.toBeNull();
  }
  expect(css).not.toMatch(/forced-color-adjust:\s*none/);
  expect(css).toMatch(/@media \(forced-colors: active\)\s*\{\s*\.state-glyph(?:\[data-visual\])?\s*\{\s*color: CanvasText;/);
  expect(css).toMatch(/@media \(forced-colors: active\)[\s\S]*forced-color-adjust:\s*auto;/);
  expect(css.indexOf("@media (forced-colors: active)")).toBeGreaterThan(css.indexOf("var(--agent-sleeping)"));
});

// S-VI-2, S-GL-7: all existing state and unread mappings, labels and interaction containers survive.
for (const consumer of ["card", "header", "pane", "palette"] as const) {
  // S-VI-2, S-GL-7
  test.each(states)(`card_header_pane_palette_queue_use_the_glyph: ${consumer} %s unread=%s`, async (state, unread, visual) => {
    const session = mkSession({ id: "glyph-session", title: "Glyph session", state, unread });
    const api = new FakeApi();
    api.sessions.splice(0, api.sessions.length, session);
    const node = consumer === "card" ? <SessionCard session={session} layout="detailed" onOpen={() => {}} onContextMenu={() => {}} />
      : consumer === "header" ? <ChatHeader session={session} />
      : consumer === "pane" ? <GridPane session={session} peek={undefined} selected={false} onSelect={() => {}} onOpen={() => {}} onAnswer={() => {}} inputRef={null} />
      : <Palette />;
    const view = renderWithApi(node, api);
    if (consumer === "palette") {
      await act(async () => { await useSessions.getState().load(api); useUi.getState().setPaletteOpen(true); });
    }
    const root = consumer === "palette" ? screen.getByRole("option", { name: /Glyph session/ }) : view.container;
    expect(root.querySelector(`svg[data-visual="${visual}"]`)).not.toBeNull();
    expect(root.querySelector(".wst, .palette-status")).toBeNull();
    if (consumer === "card") expect(screen.getByRole("button")).toHaveAccessibleName(expect.stringContaining(t(`state.${state}`)));
    else if (consumer === "palette") {
      expect(root).toHaveAccessibleName(expect.stringContaining(t(`state.${state}`)));
      expect(root).toHaveAttribute("title", t(`state.${state}`));
    }
    else expect(root).toHaveTextContent(t(`state.${state}`));
  });
}

// S-VI-2, S-GL-7: preserve queue eligibility/order/count; a spawn request needs attention even while its lead works.
test("card_header_pane_palette_queue_use_the_glyph: queue keeps eligible rows only", async () => {
  const sessions = ["working", "needs_permission", "error", "done", "sleeping"].map((state, i) => mkSession({ id: `glyph-${i}`, title: `Glyph ${i}`, state: state as Session["state"] }));
  const api = new FakeApi();
  api.sessions.splice(0, api.sessions.length, ...sessions);
  const { user } = renderWithApi(<NeedsQueue />, api);
  await act(async () => {
    await useSessions.getState().load(api);
    useTeam.setState({ pending: [mkSpawn({ request_id: "glyph-spawn", lead_id: sessions[0]!.id })] });
  });
  const trigger = screen.getByRole("button", { name: t("needs.button", { n: 3 }) });
  await user.click(trigger);
  const rows = screen.getAllByRole("group");
  expect(rows).toHaveLength(3);
  expect(rows.map(row => row.querySelector("svg[data-visual]")?.getAttribute("data-visual"))).toEqual(["attention", "fail", "attention"]);
  expect(rows.map(row => row.getAttribute("data-session-id"))).toEqual(["glyph-1", "glyph-2", null]);
  expect(rows[2]).toHaveAttribute("data-request-id", "glyph-spawn");
  for (const row of rows) {
    expect(row.querySelector("svg[data-visual]")).toHaveAttribute("aria-hidden", "true");
    expect(row.querySelector(".wst, .palette-status")).toBeNull();
    expect(within(row).getByRole("button", { name: t("needs.open") })).toBeInTheDocument();
  }
});
