import { useEffect, useMemo, useState } from "react";
import type { KeepAwake } from "../../bindings/KeepAwake";
import type { Provider } from "../../bindings/Provider";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { describeError } from "../../ipc/errorText";
import { sessionsListReady, useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTeam } from "../../state/team";
import { useUsage } from "../../state/usage";
import { flash } from "../../ui/flash";
import { ChipLabel } from "../../ui/ChipLabel";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { providerChip, sessionCounts } from "./chips";
import { UsagePopover } from "./UsagePopover";
import { MonitorChips } from "./MonitorChips";
import "./statusbar.css";

/** What a click on the keep-awake button sets next: Auto → On → Off → Auto. */
const NEXT: Record<KeepAwake, KeepAwake> = { auto: "on", on: "off", off: "auto" };

/**
 * The 24 px bar at the bottom (S-ST-1/2). Left: a chip per provider with its highest usage ("Claude 82%"), amber from 80 %
 * and red from 100 %; a provider with no reading yet shows "—" and a tooltip saying why; a press opens every account's
 * numbers. Right: Keep awake, which cycles on click and is applied by the
 * core (`PowerSink`), and "N working · M need you".
 */
export function StatusBar() {
  const t = useT();
  const api = useApi();
  const byKey = useUsage(s => s.byKey);
  const byId = useSessions(s => s.byId);
  const sessionsReady = useSessions(sessionsListReady);
  const mode = useSettings(s => s.settings?.keep_awake) ?? "auto";
  const statusbar = useSettings(s => s.settings?.statusbar) ?? SETTINGS_BLOCK_DEFAULTS.statusbar;
  const [open, setOpen] = useState<{ provider: Provider; anchor: HTMLElement } | null>(null);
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

  return (
    <footer className="statusbar" role="contentinfo" aria-label={t("statusbar.label")}>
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
                <Icon name="activity" size={12} />
                {name}
                {chip
                  ? <><span className={`usage-dot ${chip.level}`} aria-hidden="true" /><span className="sbi-percent">{percent}%</span></>
                  : <span className="sbi-percent">{t("status.p8.noUsageMark")}</span>}
              </button>
            </Tooltip>
          );
        })}
      </div>
      <div className="sp" />
      <div className="slot" data-slot="right">
        <Tooltip content={awakeLabel} side="top">
          <button type="button" className="btn btn-ghost btn-xs sbi sbi-awake" aria-label={awakeLabel} onClick={() => void cycleAwake()}>
            <Icon name="zap" size={12} />
            <ChipLabel value={awakeValue} options={(["auto", "on", "off"] as const).map(value => t(`status.p8.awake.${value}`))} />
          </button>
        </Tooltip>
        {statusbar.show_monitor && <MonitorChips />}
        {sessionsReady && counts.working + counts.needYou > 0 ? <Tooltip content={t("status.counts", counts)} side="top"><span className="sbi static" aria-label={t("status.counts", counts)}><ChipLabel value={t("status.counts", counts)} options={[t("status.counts", { working: 99, needYou: 99 })]} /></span></Tooltip> : null}
      </div>
      {open && shown(open.provider) ? <UsagePopover provider={open.provider} anchor={open.anchor} onClose={() => setOpen(null)} /> : null}
    </footer>
  );
}
