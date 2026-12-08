import { useEffect, useMemo, useRef, useState } from "react";
import type { KeepAwake } from "../../bindings/KeepAwake";
import type { Provider } from "../../bindings/Provider";
import type { StatusbarSettings } from "../../bindings/StatusbarSettings";
import { t, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { sessionsListReady, useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTeam } from "../../state/team";
import { useUsage } from "../../state/usage";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { ChipLabel } from "../../ui/ChipLabel";
import { Icon } from "../../ui/Icon";
import { Menu, type MenuItem } from "../../ui/Menu";
import { composing } from "../../ui/hotkeys";
import { Tooltip } from "../../ui/Tooltip";
import { StateGlyph } from "../../ui/StateGlyph";
import { NeedsQueue } from "../needs/NeedsQueue";
import { useSettingsBlock } from "../settings/useSettingsBlock";
import { providerChip, sessionCounts } from "./chips";
import { UsagePopover } from "./UsagePopover";
import { MonitorChips } from "./MonitorChips";
import "./statusbar.css";

/** What a click on the keep-awake button sets next: Auto → On → Off → Auto. */
const NEXT: Record<KeepAwake, KeepAwake> = { auto: "on", on: "off", off: "auto" };

const VISIBILITY_ROWS = [
  ["show_claude", "status.provider.claude"],
  ["show_codex", "status.provider.codex"],
  ["show_monitor", "statusbar.cpuRam"],
] as const;

function statusBarMenu(settings: StatusbarSettings, save: (next: StatusbarSettings) => void): MenuItem[] {
  return VISIBILITY_ROWS.map(([field, label]) => ({
    kind: "item",
    label: t(label),
    checked: settings[field],
    onSelect: () => save({ ...settings, [field]: !settings[field] }),
  }));
}

/**
 * The 24 px ledger (S-VI-6, S-UX-9). Provider usage opens account details; keep-awake cycles its setting;
 * separate running/error counts open the grid, and needs-you opens the existing queue.
 */
export function StatusBar() {
  const t = useT();
  const api = useApi();
  const byKey = useUsage(s => s.byKey);
  const byId = useSessions(s => s.byId);
  const sessionsReady = useSessions(sessionsListReady);
  const mode = useSettings(s => s.settings?.keep_awake) ?? "auto";
  const [statusbar, saveStatusbar] = useSettingsBlock("statusbar");
  const [open, setOpen] = useState<{ provider: Provider; anchor: HTMLElement } | null>(null);
  const [visibility, setVisibility] = useState<{ anchor?: HTMLElement; point?: { x: number; y: number } } | null>(null);
  const pendingSave = useRef(Promise.resolve());
  const awakeButton = useRef<HTMLButtonElement>(null);
  const shown = (provider: Provider) => provider === "claude" ? statusbar.show_claude : statusbar.show_codex;
  useEffect(() => {
    if (open && !(open.provider === "claude" ? statusbar.show_claude : statusbar.show_codex)) setOpen(null);
  }, [open, statusbar.show_claude, statusbar.show_codex]);

  useEffect(() => {
    useUsage.getState().load().catch(e => console.error("could not read the usage", e));
  }, [api]);

  const chips = useMemo(() => providerChip(Object.values(byKey)), [byKey]);
  const requests = useTeam(s => s.pending);
  const counts = useMemo(() => sessionCounts(Object.values(byId), requests), [byId, requests]);
  const awakeValue = t(`status.p8.awake.${mode}`);
  const awakeLabel = t("status.p8.awakeLabel", { value: awakeValue });

  async function cycleAwake() {
    const current = useSettings.getState().settings?.keep_awake ?? "auto";
    try {
      // the store follows the answer, so the label changes even where `settings-changed` is not wired (a test, the bar alone)
      useSettings.getState().set(await api.settingsSet({ keep_awake: NEXT[current] }));
    } catch (e) {
      flash(describeError(e));
    }
  }

  function saveVisibility(next: StatusbarSettings) {
    const changed = VISIBILITY_ROWS.find(([field]) => statusbar[field] !== next[field]);
    if (!changed) return;
    const [field] = changed;
    const anchor = visibility?.anchor;
    // The API replaces whole blocks. Apply each choice to the latest saved block once earlier writes have finished.
    pendingSave.current = pendingSave.current.then(async () => {
      const current = useSettings.getState().settings?.statusbar ?? statusbar;
      const restoreFocus = anchor === document.activeElement;
      await saveStatusbar({ ...current, [field]: next[field] });
      if (restoreFocus) requestAnimationFrame(() => {
        if (!anchor?.isConnected && document.activeElement === document.body) awakeButton.current?.focus({ preventScroll: true });
      });
    }).catch(e => flash(describeError(e)));
  }

  return (
    <footer
      className="statusbar"
      role="contentinfo"
      aria-label={t("statusbar.label")}
      onContextMenu={e => {
        if (!(e.target instanceof Element) || !e.currentTarget.contains(e.target)) return;
        e.preventDefault();
        const anchor = e.target.closest<HTMLButtonElement>("button.sbi, button.needs-trigger");
        setOpen(null);
        setVisibility(anchor ? { anchor } : { point: { x: e.clientX, y: e.clientY } });
      }}
      onKeyDown={e => {
        if (composing(e) || !(e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey))) return;
        if (!(e.target instanceof HTMLButtonElement) || !e.currentTarget.contains(e.target)) return;
        e.preventDefault();
        e.stopPropagation();
        setOpen(null);
        setVisibility({ anchor: e.target });
      }}
      onClickCapture={e => {
        if (e.target instanceof Node && visibility?.anchor?.contains(e.target)) setVisibility(null);
      }}
    >
      <div className="slot" data-slot="left">
        {(["claude", "codex"] as const).filter(shown).map(provider => {
          const chip = chips.find(chip => chip.provider === provider);
          const percent = chip && (statusbar.usage_display === "remaining" ? 100 - chip.percent : chip.percent);
          const name = t(`status.provider.${provider}`);
          const label = t("accounts.chipAria", { provider: name });
          const state = chip ? `${percent}%, ${t(`status.p8.level.${chip.level}`)}` : t("status.p8.noUsage", { provider: name });
          const description = `${label}, ${state}`;
          return (
            <Tooltip key={provider} content={state} side="top">
              <button
                type="button"
                className={`btn btn-ghost btn-xs sbi sbi-provider ${chip?.level ?? "no-data"}`}
                aria-haspopup="menu"
                aria-expanded={open?.provider === provider}
                aria-label={description}
                onClick={e => {
                  const anchor = e.currentTarget;
                  setOpen(o => (o?.provider === provider ? null : { provider, anchor }));
                }}
              >
                <Icon name={provider} size={12} />{name}
                {chip
                  ? <><span className="provider-track" aria-hidden="true"><i className={chip.level} style={{ width: `${Math.min(100, chip.percent)}%` }} /></span><span className="sbi-percent">{percent}%</span></>
                  : <span className="sbi-percent">{t("status.p8.noUsageMark")}</span>}
              </button>
            </Tooltip>
          );
        })}
      </div>
      <div className="sp" />
      <div className="slot" data-slot="right">
        <Tooltip content={awakeLabel} side="top">
          <button ref={awakeButton} type="button" className="btn btn-ghost btn-xs sbi sbi-awake" aria-label={awakeLabel} onClick={() => void cycleAwake()}>
            <ChipLabel value={awakeLabel} options={(["auto", "on", "off"] as const).map(value => t("status.p8.awakeLabel", { value: t(`status.p8.awake.${value}`) }))} />
          </button>
        </Tooltip>
        {statusbar.show_monitor && <MonitorChips />}
        {sessionsReady && counts.working > 0 && <button type="button" className="sbi sbi-count" onClick={() => useUi.getState().openGrid("running")}>
          <StateGlyph visual="work" size={12} /><span>{t("look05.working", { n: counts.working })}</span>
        </button>}
        {sessionsReady && counts.errors > 0 && <button type="button" className="sbi sbi-count" onClick={() => useUi.getState().openGrid("errors")}>
          <StateGlyph visual="fail" size={12} /><span>{t("look05.errors", { n: counts.errors })}</span>
        </button>}
        <NeedsQueue trigger="ledger" />
      </div>
      {open && shown(open.provider) ? <UsagePopover provider={open.provider} anchor={open.anchor} onClose={() => setOpen(null)} /> : null}
      {visibility && <Menu
        {...visibility}
        placement="above"
        returnFocusOnTab
        label={t("statusbar.menu")}
        items={statusBarMenu(statusbar, saveVisibility)}
        onClose={() => setVisibility(null)}
      />}
    </footer>
  );
}
