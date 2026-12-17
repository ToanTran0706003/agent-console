import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n";
import { Icon } from "../ui/Icon";
import { Menu } from "../ui/Menu";
import { Tooltip } from "../ui/Tooltip";
import { listId, useSessionRows, useWorkspaceStatus, type SessionListActions } from "./WorkspaceList";

const activityStates = ["needs_permission", "waiting_input", "error", "working"] as const;
type ActivityState = typeof activityStates[number];

export function ActivityInbox({ active, currentId, actions }: { active: boolean; currentId: string | null; actions: SessionListActions }) {
  const t = useT();
  const { projects, sessions, status, refresh } = useWorkspaceStatus();
  const { nav, row, popup } = useSessionRows(actions, active, currentId);
  const [filter, setFilter] = useState<ActivityState | "all">("all");
  const [filterOpen, setFilterOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const filterButton = useRef<HTMLButtonElement>(null);
  const searchInput = useRef<HTMLInputElement>(null);
  useEffect(() => { if (!active) setFilterOpen(false); }, [active]);
  useEffect(() => { if (searchOpen) searchInput.current?.focus(); }, [searchOpen]);
  if (!active) return null;
  const visibleIds = new Set(projects.filter(p => !p.hidden).map(p => p.id));
  const term = query.trim().toLocaleLowerCase();
  const rows = sessions.filter(s => visibleIds.has(s.project_id)
    && activityStates.some(state => state === s.state) && (filter === "all" || s.state === filter)
    && (!term || s.title.toLocaleLowerCase().includes(term)));
  const filtered = filter !== "all" || !!term;
  const label = t("next.frame.activity");
  const filterLabel = t("next.activity.filter");
  const searchLabel = t("next.activity.search");
  const statusLabel = (state: typeof filter) => state === "all" ? t("next.activity.all") : t("state." + state);
  function clearFilters() {
    setFilter("all");
    setQuery("");
    (searchInput.current ?? filterButton.current)?.focus();
  }
  return <nav ref={nav} id={listId} className="project-list" aria-label={label}>
    {popup}
    <div className="workspace-controls">
      <div className="workspace-header activity-heading">
        <h2>{label}</h2>
        <output aria-label={t("next.activity.count")}>{rows.length}</output>
      </div>
      <div className="activity-toolbar">
        <button type="button" className="btn btn-ghost btn-sm" ref={filterButton} aria-label={filterLabel}
          aria-haspopup="menu" aria-expanded={filterOpen} onClick={() => setFilterOpen(!filterOpen)}>
          <Icon name="sliders" size={14} /><span>{statusLabel(filter)}</span><Icon name="chevd" size={12} />
        </button>
        <Tooltip content={searchLabel} side="right">
          <button type="button" className="btn btn-ghost btn-sm activity-search-toggle" aria-label={searchLabel}
            aria-expanded={searchOpen} onClick={() => { setSearchOpen(!searchOpen); if (searchOpen) setQuery(""); }}>
            <Icon name="search" size={14} />
          </button>
        </Tooltip>
        {filterOpen && filterButton.current && <Menu anchor={filterButton.current} label={filterLabel}
          className="workspace-session-menu" showClippedLabels returnFocusOnTab onClose={() => setFilterOpen(false)}
          items={(["all", ...activityStates] as const).map(state => ({
            kind: "item", id: state, label: statusLabel(state), checked: state === filter, onSelect: () => setFilter(state),
          }))} />}
      </div>
      {searchOpen && <input ref={searchInput} type="search" className="input input-compact activity-search"
        aria-label={searchLabel} placeholder={searchLabel} value={query} onChange={event => setQuery(event.target.value)} />}
    </div>
    {status}
    <div className="sidebar-scroll">
      {!status && !rows.length && <div className="activity-empty">
        <Icon name={filtered ? "search" : "bell"} size={20} />
        <span>{t(filtered ? "next.activity.noMatches" : "next.frame.activityEmpty")}</span>
        {filtered
          ? <button type="button" className="btn btn-ghost btn-sm" onClick={clearFilters}>
            {t("next.activity.clear")}
          </button>
          : <button type="button" className="btn btn-ghost btn-sm" onClick={refresh}>{t("changes.refresh")}</button>}
      </div>}
      {rows.map(s => row(s, false))}
    </div>
  </nav>;
}
