import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useT } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi, type SettingsSection } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { useHotkey } from "../../ui/hotkeys";
import { useOverlayStore } from "../../ui/overlay";
import { statusVisual } from "../sidebar/status";
import { buildResults, type PaletteItem } from "./search";
import "./palette.css";

const SECTIONS: SettingsSection[] = ["general", "agents", "accounts", "notifications", "git", "projects", "hosts", "shortcuts", "about"];

export function Palette() {
  const open = useUi(s => s.paletteOpen);
  return open ? <OpenPalette /> : null;
}

function OpenPalette() {
  const t = useT();
  const byId = useSessions(s => s.byId);
  const projects = useProjects(s => s.projects);
  const accounts = useAccounts(s => s.list);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const row = useRef<HTMLDivElement>(null);
  const id = useId();
  const isTop = useOverlayStore(s => [...s.open].at(-1) === id);
  const listId = `${id}-list`;
  const close = () => useUi.getState().setPaletteOpen(false);
  const currentProject = () => {
    const sid = useUi.getState().currentSessionId;
    return sid ? useSessions.getState().byId[sid]?.project_id : undefined;
  };
  const action = (id: string, title: string, icon: PaletteItem["icon"], run: () => void, kbd?: string): PaletteItem =>
    ({ id, title, icon, run, kbd, badge: t("palette.action") });
  const actions: PaletteItem[] = [
    action("split", t("sidebar.splitView"), "grid", () => useUi.getState().setView("grid")),
    action("new", t("create.title"), "plus", () => useUi.getState().openCreate({ projectId: currentProject() }), "Ctrl+N"),
    action("addProject", t("sidebar.addProject"), "folder", () => useUi.getState().openDialog({ kind: "addProject" })),
    action("theme", t("palette.toggleTheme"), "moon", () => {
      const ui = useUi.getState();
      ui.setTheme(ui.theme === "dark" ? "light" : "dark");
    }),
    action("language", t("palette.switchLanguage"), "chat", () => {
      const ui = useUi.getState();
      ui.setLanguage(ui.language === "vi" ? "en" : "vi");
    }),
    action("sidebar", t("palette.toggleSidebar"), "chevl", () => {
      const ui = useUi.getState();
      ui.setSidebarCollapsed(!ui.sidebarCollapsed);
    }, "Ctrl+B"),
    // a provider with a single account has nothing to switch to (S-AC-11)
    ...(["claude", "codex"] as const)
      .filter(p => accounts.filter(a => a.provider === p).length > 1)
      .map(p => action(`switch-${p}`, t("palette.switchAccount", { provider: t(`status.provider.${p}`) }), "users", () => useAccounts.getState().openDialog({ kind: "pick", provider: p }))),
    action("setupAccounts", t("palette.setupAccounts"), "users", () => useAccounts.getState().openSetup()),
    ...SECTIONS.map(section => ({
      id: `settings-${section}`,
      title: t("palette.settingsSection", { section: t(`settings.section.${section}`) }),
      badge: t("sidebar.settings"),
      icon: "gear" as const,
      run: () => useUi.getState().openSettings(section),
    })),
  ];
  const groups = buildResults(query, {
    sessions: Object.values(byId), projects, actions,
    onCreate: name => useUi.getState().openCreate({ name, projectId: currentProject() }),
  }, t);
  const items = groups.flatMap(g => g.items);
  const index = Math.min(selected, Math.max(0, items.length - 1));
  const run = (item = items[index]) => {
    if (!item) return;
    close();
    item.run();
  };
  const options = { allowInInput: true, allowWithOverlay: true, enabled: isTop };
  useHotkey("arrowdown", () => setSelected((index + 1) % Math.max(1, items.length)), options);
  useHotkey("arrowup", () => setSelected((index - 1 + items.length) % Math.max(1, items.length)), options);
  useHotkey("enter", () => run(), options);
  useHotkey("escape", close, options);
  // The input is the palette's only tab stop; keep focus inside the dialog.
  useHotkey("tab", () => input.current?.focus(), options);
  useHotkey("shift+tab", () => input.current?.focus(), options);

  useLayoutEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    useOverlayStore.getState().openOverlay(id);
    input.current?.focus();
    return () => {
      useOverlayStore.getState().closeOverlay(id);
      if (before?.isConnected) before.focus();
    };
  }, [id]);
  // a block body: Chromium answers scrollIntoView() with a Promise, and an effect must return a clean-up function or nothing
  useEffect(() => {
    row.current?.scrollIntoView?.({ block: "nearest" });
  }, [index, query]);

  let next = 0;
  return createPortal(
    <div className="palette-backdrop" onMouseDown={e => { if (e.target === e.currentTarget) close(); }}>
      <div className="palette" role="dialog" aria-modal="true" aria-label={t("palette.title")}>
        <div className="palette-input">
          <Icon name="search" size={20} />
          <input ref={input} role="combobox" aria-label={t("palette.title")} aria-autocomplete="list" aria-expanded="true"
            aria-controls={listId} aria-activedescendant={items[index] ? `${id}-option-${index}` : undefined}
            placeholder={t("palette.placeholder")} value={query} onChange={e => { setQuery(e.target.value); setSelected(0); }} />
        </div>
        <div id={listId} role="listbox" aria-label={t("palette.title")} className="palette-list">
          {groups.map(group => (
            <div key={group.id} role="group" aria-label={group.label}>
              <div className="palette-heading" aria-hidden="true">{group.label}</div>
              {group.items.map(item => {
                const i = next++;
                const session = byId[item.id];
                return (
                  <div key={item.id} id={`${id}-option-${i}`} role="option" aria-selected={i === index}
                    className="palette-row" ref={i === index ? row : undefined}
                    onMouseEnter={() => setSelected(i)} onMouseMove={() => setSelected(i)} onMouseDown={e => e.preventDefault()} onClick={() => run(item)}>
                    {item.status ? <span aria-hidden="true" className={`palette-status ${session ? statusVisual(session) : "idle"}`} /> : <Icon name={item.icon ?? "search"} />}
                    <span className="palette-text"><b>{item.title}</b>{item.sub && <small>{item.sub}</small>}</span>
                    {item.kbd && <kbd>{item.kbd}</kbd>}<span className="palette-badge">{item.badge}</span>
                  </div>
                );
              })}
            </div>
          ))}
          {items.length === 0 && <div className="palette-empty">{t("palette.empty")}</div>}
        </div>
        <div className="palette-footer">
          <span><kbd>↑</kbd> <kbd>↓</kbd> {t("palette.move")}</span>
          <span><kbd>Enter</kbd> {t("palette.open")}</span>
          <span><kbd>Esc</kbd> {t("palette.close")}</span>
        </div>
      </div>
    </div>, document.body,
  );
}
