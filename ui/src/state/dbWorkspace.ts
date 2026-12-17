import { useCallback, type SetStateAction } from "react";
import { create } from "zustand";
import type { DbConnection } from "../bindings/DbConnection";
import type { ObjectLocation } from "../features/db/catalog";
import { resetters } from "./registry";
import type { LoadState } from "./settings";

export type DbRunMeta = { keyword: string; rows: number | null; durationMs: number; finishedAt: string; sqlstate?: string; failed: boolean };
export type DbTabState =
  | { kind: "query"; id: string; connectionId: string; database: string; number: number; name?: string; sql: string; defaultSchema?: string; editorSize?: number; lastRun?: DbRunMeta; preview?: false }
  | { kind: "object"; id: string; connectionId: string; location: ObjectLocation; mode: "data" | "structure" | "ddl"; preview: boolean; dataFilter?: string; dataSort?: { column: string; desc: boolean } };
export interface DbWorkspace { version: 1; currentConnectionId: string | null; selectedDatabase: Record<string, string>; tabs: DbTabState[]; activeTabId: string | null; recent: Record<string, ObjectLocation[]>; panelWidth: number }
export const DB_WORKSPACE_KEY = "ac.db.workspace";
const NOTICE_KEY = `${DB_WORKSPACE_KEY}.trimmed`;
const LEGACY_WIDTH_KEY = "ac.db.panelWidth";
const empty = (): DbWorkspace => ({ version: 1, currentConnectionId: null, selectedDatabase: {}, tabs: [], activeTabId: null, recent: {}, panelWidth: 280 });
const bytes = (value: unknown) => new TextEncoder().encode(JSON.stringify(value)).length;
const record = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value: unknown): value is string => typeof value === "string";
const width = (value: number) => Number.isFinite(value) ? Math.max(240, Math.min(360, Math.round(value))) : 280;
function cap(value: string, budget: number) {
  if (new TextEncoder().encode(value).length <= budget) return value;
  let size = 0, end = 0;
  for (const char of value) { size += new TextEncoder().encode(char).length; if (size > budget) break; end += char.length; }
  return value.slice(0, end);
}
function location(value: unknown): value is ObjectLocation {
  if (!record(value) || !text(value.database) || !text(value.schema) || !record(value.object)) return false;
  return text(value.object.name) && (value.object.signature === null || text(value.object.signature)) &&
    ["table", "partitioned_table", "foreign_table", "view", "materialized_view", "function", "aggregate", "procedure", "sequence"].includes(String(value.object.kind));
}
function cleanLocation(value: ObjectLocation): ObjectLocation {
  return { database: cap(value.database, 1024), schema: cap(value.schema, 1024), object: {
    name: cap(value.object.name, 1024), kind: value.object.kind, signature: value.object.signature === null ? null : cap(value.object.signature, 4096), row_estimate: null,
  } };
}
function validTab(value: unknown): value is DbTabState {
  if (!record(value) || !text(value.id) || !text(value.connectionId)) return false;
  return value.kind === "query" ? text(value.sql) && text(value.database) && typeof value.number === "number" && Number.isFinite(value.number)
    : value.kind === "object" && location(value.location) && ["data", "structure", "ddl"].includes(String(value.mode));
}
function cleanTab(tab: DbTabState): DbTabState {
  const common = { id: cap(tab.id, 4096), connectionId: cap(tab.connectionId, 1024) };
  if (tab.kind === "object") return { ...common, kind: "object", location: cleanLocation(tab.location), mode: tab.mode, preview: Boolean(tab.preview),
    dataFilter: text(tab.dataFilter) ? cap(tab.dataFilter, 16_384) : undefined,
    dataSort: record(tab.dataSort) && text(tab.dataSort.column) ? { column: cap(tab.dataSort.column, 1024), desc: Boolean(tab.dataSort.desc) } : undefined };
  const meta = tab.lastRun;
  return { ...common, kind: "query", database: cap(tab.database, 1024), number: tab.number, name: text(tab.name) ? cap(tab.name, 1024) : undefined,
    sql: cap(tab.sql, 256 * 1024), defaultSchema: text(tab.defaultSchema) ? cap(tab.defaultSchema, 1024) : undefined,
    editorSize: typeof tab.editorSize === "number" ? Math.max(20, Math.min(75, tab.editorSize)) : undefined,
    lastRun: record(meta) && text(meta.keyword) && text(meta.finishedAt) && Number.isFinite(meta.durationMs) ? {
      keyword: cap(meta.keyword, 64), rows: typeof meta.rows === "number" && Number.isFinite(meta.rows) ? meta.rows : null,
      durationMs: meta.durationMs, finishedAt: cap(meta.finishedAt, 64), failed: Boolean(meta.failed),
      sqlstate: text(meta.sqlstate) ? cap(meta.sqlstate, 5) : undefined,
    } : undefined };
}
export function persistable(w: DbWorkspace): DbWorkspace {
  const tabs = w.tabs.slice(-30);
  const active = w.tabs.find(tab => tab.id === w.activeTabId);
  if (active && !tabs.includes(active)) tabs[0] = active;
  const result: DbWorkspace = { version: 1, currentConnectionId: w.currentConnectionId === null ? null : cap(w.currentConnectionId, 1024), panelWidth: width(w.panelWidth),
    tabs: tabs.map(cleanTab), activeTabId: w.activeTabId === null ? null : cap(w.activeTabId, 4096),
    selectedDatabase: Object.fromEntries(Object.entries(w.selectedDatabase).slice(-100).filter(([, value]) => text(value)).map(([id, value]) => [cap(id, 1024), cap(value, 1024)])),
    recent: Object.fromEntries(Object.entries(w.recent).slice(-100).map(([id, values]) => [cap(id, 1024), values.filter(location).slice(0, 10).map(cleanLocation)])) };
  for (const tab of [...result.tabs.filter(tab => tab.id !== result.activeTabId), ...result.tabs.filter(tab => tab.id === result.activeTabId)]) {
    if (bytes(result) <= 1024 * 1024) break;
    if (tab.kind === "query") tab.sql = "";
  }
  while (bytes(result) > 1024 * 1024 && result.tabs.length) result.tabs.splice(result.tabs.findIndex(tab => tab.id !== result.activeTabId), 1);
  if (bytes(result) > 1024 * 1024) { result.recent = {}; result.selectedDatabase = {}; }
  if (!result.tabs.some(tab => tab.id === result.activeTabId)) result.activeTabId = result.tabs.at(-1)?.id ?? null;
  return result;
}
type RestoredWorkspace = { workspace: DbWorkspace; dropped: number; loadState: "ready" | "error"; hasPanelWidth: boolean };

export function restore(raw: string | null, connections: DbConnection[]): RestoredWorkspace {
  if (raw === null) return { workspace: empty(), dropped: 0, loadState: "ready", hasPanelWidth: false };
  const failed: RestoredWorkspace = { workspace: empty(), dropped: 0, loadState: "error", hasPanelWidth: false };
  try {
    const value: unknown = JSON.parse(raw);
    if (!record(value) || value.version !== 1 || !Array.isArray(value.tabs)) return failed;
    const hasPanelWidth = typeof value.panelWidth === "number" && Number.isFinite(value.panelWidth);
    const w: DbWorkspace = { ...empty(), tabs: value.tabs.filter(validTab),
      currentConnectionId: text(value.currentConnectionId) ? value.currentConnectionId : null,
      activeTabId: text(value.activeTabId) ? value.activeTabId : null,
      panelWidth: typeof value.panelWidth === "number" ? value.panelWidth : 280,
      selectedDatabase: record(value.selectedDatabase) ? value.selectedDatabase as Record<string, string> : {},
      recent: record(value.recent) ? value.recent as Record<string, ObjectLocation[]> : {} };
    const ids = new Set(connections.map(item => item.id));
    const tabs = w.tabs.filter(tab => ids.has(tab.connectionId));
    const workspace = persistable({ ...w, tabs, recent: {}, selectedDatabase: Object.fromEntries(Object.entries(w.selectedDatabase).filter(([id]) => ids.has(id))) });
    workspace.recent = Object.fromEntries(Object.entries(w.recent).filter(([id, entries]) => ids.has(id) && Array.isArray(entries)).map(([id, entries]) => [id, (entries as unknown[]).filter(location).slice(0, 10).map(cleanLocation)]));
    workspace.currentConnectionId = ids.has(w.currentConnectionId ?? "") ? w.currentConnectionId : connections[0]?.id ?? null;
    workspace.tabs = workspace.tabs.map(tab => tab.kind === "object" ? { ...tab, mode: "structure" as const } : tab);
    const valid = value.tabs.every(validTab)
      && (value.panelWidth === undefined || hasPanelWidth)
      && (value.currentConnectionId == null || text(value.currentConnectionId))
      && (value.activeTabId == null || text(value.activeTabId))
      && (value.selectedDatabase === undefined || (record(value.selectedDatabase) && Object.values(value.selectedDatabase).every(text)))
      && (value.recent === undefined || (record(value.recent) && Object.values(value.recent).every(entries => Array.isArray(entries) && entries.every(location))));
    const loadState = valid ? "ready" : "error";
    return { workspace: persistable(workspace), dropped: value.tabs.length - tabs.length, loadState, hasPanelWidth };
  } catch { return failed; }
}

let timer: ReturnType<typeof setTimeout> | undefined;
let connections: DbConnection[] = [];
let pending: ((w: DbWorkspace) => DbWorkspace)[] = [];
let dirty = false;
let migratedWidth: string | null = null;
type WorkspaceState = { workspace: DbWorkspace; initialized: boolean; loadState: LoadState; dropped: number; trimmed: boolean; memory: Record<string, unknown>;
  initialize(connections: DbConnection[]): void; retryLoad(): void; update(change: (w: DbWorkspace) => DbWorkspace): void;
  patchTab(id: string, patch: Partial<DbTabState>): void };
export const useDbWorkspace = create<WorkspaceState>((set, get) => ({ workspace: empty(), initialized: false, loadState: "loading", dropped: 0, trimmed: false, memory: {},
  initialize(available) {
    connections = available;
    if (get().loadState === "loading") get().retryLoad();
  },
  retryLoad() {
    if (get().loadState === "ready") return;
    const first = !get().initialized;
    let restored: RestoredWorkspace | undefined;
    let legacy: string | null;
    let trimmed: boolean;
    try {
      restored = restore(localStorage.getItem(DB_WORKSPACE_KEY), connections);
      legacy = localStorage.getItem(LEGACY_WIDTH_KEY);
      trimmed = localStorage.getItem(NOTICE_KEY) === "1";
      if (restored.loadState === "error" || (legacy !== null && (!legacy.trim() || !Number.isFinite(Number(legacy))))) {
        throw new Error("Unreadable database workspace");
      }
    } catch {
      const workspace = restored?.workspace ?? empty();
      workspace.currentConnectionId ??= connections[0]?.id ?? null;
      set({ initialized: true, loadState: "error", ...(first && { workspace: pending.reduce((w, change) => change(w), workspace) }) });
      return;
    }
    const { workspace, dropped, hasPanelWidth } = restored;
    workspace.currentConnectionId ??= connections[0]?.id ?? null;
    if (legacy !== null && !hasPanelWidth) workspace.panelWidth = width(Number(legacy));
    migratedWidth = legacy;
    dirty = pending.length > 0;
    const edited = pending.reduce((w, change) => change(w), workspace);
    pending = [];
    set({ workspace: edited, dropped, initialized: true, loadState: "ready", trimmed });
    if (trimmed) {
      try { localStorage.removeItem(NOTICE_KEY); } catch { /* Memory state remains usable. */ }
    }
    if (dirty || migratedWidth !== null) timer = setTimeout(flushDbWorkspace, 500);
  },
  update(change) {
    set(state => ({ workspace: change(state.workspace) }));
    if (get().loadState !== "ready") {
      // Replay edits on the decoded workspace. A fallback snapshot can omit saved tabs.
      pending.push(change);
      return;
    }
    dirty = true;
    clearTimeout(timer); timer = setTimeout(flushDbWorkspace, 500);
  },
  patchTab(id, patch) { get().update(w => ({ ...w, tabs: w.tabs.map(tab => tab.id === id ? { ...tab, ...patch,
    ...(tab.kind === "object" && ("dataFilter" in patch || "dataSort" in patch || "mode" in patch && patch.mode === "data") ? { preview: false } : {}),
  } as DbTabState : tab) })); },
}));
export function flushDbWorkspace() {
  clearTimeout(timer);
  const state = useDbWorkspace.getState();
  if (state.loadState !== "ready" || (!dirty && migratedWidth === null)) return;
  const clean = persistable(state.workspace);
  try {
    localStorage.setItem(DB_WORKSPACE_KEY, JSON.stringify(clean));
    dirty = false;
  } catch {
    return;
  }
  if (migratedWidth !== null) {
    try {
      if (localStorage.getItem(LEGACY_WIDTH_KEY) === migratedWidth) localStorage.removeItem(LEGACY_WIDTH_KEY);
      migratedWidth = null;
    } catch { /* Leave the legacy key until a later flush can remove it. */ }
  }
  try {
    if (clean.tabs.length !== state.workspace.tabs.length || clean.tabs.some(tab => tab.kind === "query" && tab.sql !== (state.workspace.tabs.find(item => item.id === tab.id) as { sql?: string })?.sql)) localStorage.setItem(NOTICE_KEY, "1");
  } catch { /* A notice must not prevent saving the user's SQL. */ }
}
// Runtime payloads are never passed to persistable, including paged rows and raw plan/error detail.
export function useDbMemory<T>(key: string): [T | undefined, (value: SetStateAction<T | undefined>) => void] {
  const current = useDbWorkspace(state => state.memory[key] as T | undefined);
  const set = useCallback((value: SetStateAction<T | undefined>) => useDbWorkspace.setState(state => ({ memory: { ...state.memory,
    [key]: typeof value === "function" ? (value as (old: T | undefined) => T | undefined)(state.memory[key] as T | undefined) : value,
  } })), [key]);
  return [current, set];
}
resetters.push(() => {
  clearTimeout(timer);
  connections = [];
  pending = [];
  dirty = false;
  migratedWidth = null;
  useDbWorkspace.setState({ workspace: empty(), initialized: false, loadState: "loading", dropped: 0, trimmed: false, memory: {} });
});
