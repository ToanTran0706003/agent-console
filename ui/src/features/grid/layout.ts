import type { Session } from "../../bindings/Session";
import { activityRank } from "../../state/sessions";
import { needsYou } from "../sidebar/status";

export const GRID_PAGE = 24;
export const GAP = 12;

export function gridColumnsFor(n: number, width: number): number {
  return Math.min(gridColumns(n), Math.max(1, Math.floor((width + GAP) / (340 + GAP))));
}

/** How many columns the split view lays `n` panes in (S-SV-1): up to 4 in two, 9 in three, 16 in four, more in five. */
export function gridColumns(n: number): number {
  return n <= 4 ? 2 : n <= 9 ? 3 : n <= 16 ? 4 : 5;
}

/** The pills of the top bar: everything that is not done, what waits for the user, what works, what sleeps. */
export type GridFilter = "all" | "need" | "running" | "sleeping";
export const GRID_FILTERS: readonly GridFilter[] = ["all", "need", "running", "sleeping"];

const keeps: Record<GridFilter, (s: Session) => boolean> = {
  all: () => true,
  need: needsYou,
  running: s => s.state === "working",
  sleeping: s => s.state === "sleeping",
};

/**
 * The sessions that get a pane: not the finished ones, only those on the picked host (`null`: every host), and those the
 * pill keeps. What needs the user comes first, then what works, then the quiet ones; the newest first within a kind.
 */
export function filterGrid(sessions: Session[], f: GridFilter, hostId: string | null): Session[] {
  return sessions
    .filter(s => s.state !== "done" && (hostId === null || s.host_id === hostId) && keeps[f](s))
    .sort((a, b) => activityRank(a) - activityRank(b) || b.updated_at.localeCompare(a.updated_at));
}
