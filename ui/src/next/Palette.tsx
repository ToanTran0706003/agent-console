import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { FileMatches } from "../bindings/FileMatches";
import type { Hit } from "../bindings/Hit";
import type { Session } from "../bindings/Session";
import { displayCombo } from "../features/settings/panes/shortcuts/actions";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useNav } from "../state/nav";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { composing } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { Modal } from "../ui/Modal";
import { binding, rank, type Action } from "./shortcuts";
import "./Palette.css";

type Results = { key: string; files?: FileMatches; hits?: Hit[]; error?: string };
type Row = Action & { state?: Session["state"]; hint?: string; keep?: boolean; fromContent?: boolean };
type Group = { name: string; rows: Row[]; score: number };

function useSearch(query: string, files: boolean, session: string | null, project: string | undefined) {
  const api = useApi();
  const workspace = useTabs(s => s.current);
  const enabled = useSettings(s => s.settings?.usage.session_search);
  const [attempt, setAttempt] = useState(0);
  const [answer, setAnswer] = useState<Results>();
  const key = JSON.stringify([query, files, session, project, workspace, enabled, attempt]);
  const search = !!query && (files ? !!session : !!enabled);
  useEffect(() => {
    setAnswer(undefined);
    if (!search) return;
    let live = true;
    async function request() {
      try {
        if (files && session) {
          const matches = await api.filesFind(session, query);
          if (live) setAnswer({ key, files: matches });
        } else {
          const status = await api.sessionSearchStatus();
          if (!live) return;
          const hits = status.enabled ? await api.sessionSearch(query) : [];
          if (live) setAnswer({ key, hits });
        }
      } catch (error) { if (live) setAnswer({ key, error: describeError(error).title }); }
    }
    const timer = setTimeout(request, 100);
    return () => { live = false; clearTimeout(timer); };
  }, [api, files, key, query, search, session]);
  const result = search && answer?.key === key ? answer : undefined;
  return { result, pending: search && !result, retry: () => setAttempt(n => n + 1) };
}

export function Palette({ actions }: { actions: Action[] }) {
  const api = useApi();
  const t = useT();
  const files = useUi(s => s.paletteMode === "files");
  const current = useUi(s => s.currentSessionId);
  const sessions = useSessions(s => s.byId);
  const projects = useProjects(s => s.projects);
  const history = useNav(s => s.history);
  const workspaces = useTabs(s => s.workspaces);
  const bindings = useSettings(s => s.settings?.shortcuts.bindings);
  const [text, setText] = useState("");
  const [project, setProject] = useState<string>();
  const [expanded, setExpanded] = useState<string[]>([]);
  const [index, setIndex] = useState(0);
  const [path, setPath] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const list = useId();
  const query = text.trim();
  const { result, pending, retry } = useSearch(query, files, current, project);
  const close = () => useUi.getState().setPaletteOpen(false);
  function change(value: string) {
    setText(value);
    setExpanded([]);
    setIndex(0);
  }
  useEffect(() => {
    let live = true;
    void api.keybindingsPath().then(value => { if (live) setPath(value); },
      error => { if (live) setPath(describeError(error).title); });
    return () => { live = false; };
  }, [api]);
  useLayoutEffect(() => { setIndex(0); setExpanded([]); input.current?.focus(); }, [files, current, project]);

  const groups: Group[] = [];
  function add(name: string, rows: Row[], matched = false) {
    const sorted = rows.map(row => ({ row, score: matched || row.fromContent ? 4 : rank(query, row.label, row.detail) }))
      .filter(item => item.score < Infinity).sort((a, b) => a.score - b.score);
    if (sorted.length) groups.push({ name, rows: sorted.map(item => item.row), score: sorted[0]!.score });
  }
  const title = t(files ? "next.actions.files" : "next.actions.search");
  if (files) {
    if (current) add(title, (result?.files?.paths ?? []).map(path => ({
      id: path, label: path, icon: "file", run: () => useUi.getState().openViewer({ kind: "file", sessionId: current, path }),
    })), true);
  } else {
    const visible = Object.values(sessions).filter(s => (query || s.id !== current) && (!project || s.project_id === project));
    const sessionRow = (session: Session): Row => ({
      id: session.id, label: session.title, state: session.state, hint: t("state." + session.state),
      detail: [projects.find(p => p.id === session.project_id)?.name, session.worktree?.branch, session.ticket].filter(Boolean).join(" · "),
      run: () => useUi.getState().openSession(session.id),
    });
    if (!query) {
      const need = visible.filter(s => s.state === "needs_permission" || s.state === "waiting_input");
      add(t("sidebar.needsYou", { n: need.length }), need.map(sessionRow));
      const recent = Array.from(new Set(history.slice().reverse())).flatMap(id => {
        const session = sessions[id];
        return session && visible.includes(session) && !need.includes(session) ? [sessionRow(session)] : [];
      });
      add(t("next.actions.recent"), recent);
    }
    if (query) add(t("palette.openTabs"), workspaces.flatMap(w => w.tabs.flatMap((tab): Row[] => {
      const owner = sessions[tab.session_id];
      if (!owner || !visible.includes(owner) || tab.kind === "session") return [];
      return [{ id: tab.id, label: tab.target ?? owner.title, detail: owner.title, icon: tab.kind === "terminal" ? "terminal" : "file",
        run: () => useUi.getState().openTab(tab) }];
    })));
    const trees = new Map<string, Row>();
    for (const s of visible) if (s.worktree) {
      const key = s.worktree.id;
      if (!query && (s.state === "sleeping" || (current && sessions[current]?.worktree?.id === key))) continue;
      if (!trees.has(key)) trees.set(key, { id: key, label: s.worktree.branch, detail: s.title, icon: "folder",
        run: () => useUi.getState().openSession(s.id) });
    }
    add(t("settings.g2.worktrees"), [...trees.values()]);
    if (query || project) add(t("palette.sessions"), visible.map(s => {
      const row = sessionRow(s);
      const hit = result?.hits?.find(item => item.session_id === s.id);
      if (hit && rank(query, row.label, row.detail) === Infinity) {
        row.detail = hit.snippet;
        row.fromContent = true;
      }
      return row;
    }));
    if (query && !project) add(t("palette.projects"), projects.map(p => ({
      id: p.id, label: p.name, icon: "folder", keep: true, run: () => { setProject(p.id); change(""); },
    })));
    const rows = actions.filter(a => a.id !== "palette").map((action): Row => {
      const { keys, conflict } = binding(action.id, bindings ?? {}, action.slot);
      const hint = [conflict && t("next.actions.conflict"), keys.map(displayCombo).join(" / ")].filter(Boolean).join(" · ");
      return Object.assign({}, action, { hint, detail: action.id === "reload" ? path : action.detail });
    });
    add(t("settings.q.run"), rows.filter(row => row.id.startsWith("quick-")));
    add(t("palette.actions"), rows.filter(row => !row.id.startsWith("quick-")));
    if (query) groups.sort((a, b) => a.score - b.score);
  }
  const options: Row[] = [];
  const sections = groups.map(({ name, rows }, i) => {
    const cap = query ? (i === 0 ? 6 : 3) : (name === t("next.actions.recent") ? 4 : 5);
    const limit = expanded.includes(name) || files ? rows.length : cap;
    const shown = rows.slice(0, limit);
    if (rows.length > limit) shown.push({ id: "more", icon: "chevd", label: t("changes.showAll") + " (" + rows.length + ")",
      keep: true, run: () => setExpanded(expanded.concat(name)) });
    const start = options.length;
    options.push(...shown);
    return { name, shown, start };
  });
  const selected = Math.min(index, options.length - 1);
  const activeId = selected < 0 ? undefined : list + "-" + selected;
  useLayoutEffect(() => {
    if (activeId) document.getElementById(activeId)?.scrollIntoView?.({ block: "nearest" });
  }, [activeId, query]);
  function choose(row?: Row) {
    if (!row || row.reason) return;
    // Let Modal restore focus before navigation, or a tab opener can reactivate the old session.
    if (!row.keep) flushSync(close);
    row.run();
  }
  const empty = files && !current ? t("palette.filesNoSession") : files && !query ? t("palette.filesHint")
    : t(files ? "palette.filesNone" : "next.actions.noMatch");
  return <Modal variant="palette" title={title} onClose={close}>
    <div className="command-input">
      <Icon name={files ? "file" : "search"} />
      {!files && project && <button onClick={() => setProject(undefined)}>{projects.find(p => p.id === project)?.name}<Icon name="x" /></button>}
      <input role="combobox" ref={input} aria-label={title} placeholder={files ? t("palette.filesHint") : title}
        aria-expanded="true" aria-controls={list} aria-activedescendant={activeId} autoComplete="off"
        value={text} onChange={event => change(event.target.value)} onKeyDown={event => {
          if (composing(event)) return;
          if (event.key === "Backspace" && !text) setProject(undefined);
          if (event.key === "Enter") { event.preventDefault(); choose(options[selected]); }
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            if (options.length) setIndex((selected + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length);
          }
        }} />
      <button title={t("palette.close")} onClick={close}><Icon name="x" /></button>
    </div>
    <div role="listbox" id={list} aria-label={title} aria-busy={pending}>
      {sections.map(({ name, shown, start }) => <div key={name} role="group" aria-label={name}>
        <h2>{name}</h2>
        {shown.map((row, i) => <div key={row.id + ":" + row.slot} role="option" id={list + "-" + (start + i)}
          aria-label={[row.label, row.detail, row.reason ?? row.hint].filter(Boolean).join(" ")}
          aria-selected={start + i === selected} aria-disabled={!!row.reason}
          onMouseDown={event => event.preventDefault()} onMouseMove={() => setIndex(start + i)} onClick={() => choose(row)}>
          {row.state ? <span className="indicator" data-state={row.state} /> : <Icon name={row.icon ?? "keyboard"} size={14} />}
          <span title={row.label}>{row.label}</span>
          {row.detail && <small title={row.detail}>{row.detail}</small>}
          <small title={row.reason ?? row.hint}>{row.reason ?? row.hint}</small>
        </div>)}
      </div>)}
    </div>
    {result?.error ? <p role="alert">{result.error} <button onClick={retry}>{t("next.frame.retry")}</button></p>
      : pending || !options.length ? <p role="status">{pending ? t("next.frame.loading") : empty}</p>
      : result?.files?.truncated && <p role="status">{t("palette.filesTruncated", { n: options.length })}</p>}
    <div className="command-help"><span>↑ ↓ {t("palette.move")}</span><span>↵ {t("palette.open")}</span><span>Esc {t("palette.close")}</span></div>
  </Modal>;
}
