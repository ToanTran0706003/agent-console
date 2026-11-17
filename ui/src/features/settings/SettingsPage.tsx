import { useEffect, useRef, useState } from "react";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { useHotkey } from "../../ui/hotkeys";
import { filterSettings } from "./filter";
import { SECTIONS, SETTING_ROWS, type SectionId } from "./rows";
import { SettingsNav } from "./SettingsNav";
import { GeneralSection } from "./sections/GeneralSection";
import { AgentsSection } from "./sections/AgentsSection";
import { NotificationsSection } from "./sections/NotificationsSection";
import { GitSection } from "./sections/GitSection";
import { AccountsSection } from "./sections/AccountsSection";
import { ProjectsSection } from "./sections/ProjectsSection";
import { HostsSection } from "./sections/HostsSection";
import { ShortcutsSection } from "./sections/ShortcutsSection";
import { AboutSection } from "./sections/AboutSection";
import "./settings.css";

export function SettingsPage({ initialSection }: { initialSection?: SectionId }) {
  const api = useApi();
  const t = useT();
  const selected = useUi(s => s.settingsSection);
  const settings = useSettings(s => s.settings);
  const [section, setSection] = useState<SectionId>(initialSection ?? selected ?? "general");
  const [query, setQuery] = useState("");
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [loadError, setLoadError] = useState("");
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => { if (initialSection ?? selected) { setSection(initialSection ?? selected!); setQuery(""); } }, [initialSection, selected]);
  useEffect(() => {
    if (useSettings.getState().settings) return;
    let live = true;
    api.settingsGet().then(s => { if (live) useSettings.getState().set(s); }, e => { if (live) setLoadError(errorText(e)); });
    return () => { live = false; };
  }, [api]);
  useHotkey("mod+f", () => search.current?.focus(), { allowInInput: true });
  const save = async (id: string, patch: SettingsPatch) => {
    try {
      useSettings.getState().set(await api.settingsSet(patch));
      if (patch.language) useUi.setState({ language: patch.language });
      if (patch.theme) useUi.setState({ theme: patch.theme });
      setErrors(e => ({ ...e, [id]: "" }));
      return true;
    } catch (e) { setErrors(old => ({ ...old, [id]: errorText(e) })); return false; }
  };
  const matches = filterSettings(query, SETTING_ROWS, t);
  const ids = new Set(matches.map(r => r.id));
  const visible = (id: string) => ids.has(id);
  const sections = query ? SECTIONS.filter(s => matches.some(r => r.section === s.id)) : SECTIONS.filter(s => s.id === section);
  const pref = settings ? { settings, errors, save, visible } : null;
  return <div className="settings-page">
    <header><h1>{t("sidebar.settings")}</h1><input ref={search} type="search" aria-label={t("settings.search")} placeholder={t("settings.search")} value={query} onChange={e => setQuery(e.target.value)} /></header>
    <SettingsNav section={section} onSelect={s => { setSection(s); setQuery(""); useUi.setState({ settingsSection: s }); }} />
    <div className="settings-content">
      {loadError && <p role="alert">{loadError}</p>}
      {pref && sections.map(s => <section key={s.id} aria-labelledby={`settings-${s.id}`}><h2 id={`settings-${s.id}`}>{t(s.id === "accounts" ? "accounts.pageTitle" : s.labelKey)}</h2>
        {s.id === "general" && <GeneralSection {...pref} />}
        {s.id === "agents" && <AgentsSection {...pref} />}
        {s.id === "notifications" && <NotificationsSection {...pref} />}
        {s.id === "git" && <GitSection {...pref} />}
        {s.id === "accounts" && <AccountsSection visible={visible} searching={query.length > 0} />}
        {s.id === "projects" && <ProjectsSection visible={visible} />}
        {s.id === "hosts" && <HostsSection visible={visible} />}
        {s.id === "shortcuts" && <ShortcutsSection visible={visible} />}
        {s.id === "about" && <AboutSection visible={visible} />}
      </section>)}
      {pref && !sections.length && <p role="status">{t("settings.noMatches")}</p>}
    </div>
  </div>;
}
