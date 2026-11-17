import { useEffect, useMemo, useState } from "react";
import type { KeepAwake } from "../../bindings/KeepAwake";
import type { Provider } from "../../bindings/Provider";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUsage } from "../../state/usage";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { providerChip, sessionCounts } from "./chips";
import { UsagePopover } from "./UsagePopover";
import "./statusbar.css";

/** What a click on the keep-awake button sets next: Auto → On → Off → Auto. */
const NEXT: Record<KeepAwake, KeepAwake> = { auto: "on", on: "off", off: "auto" };

/**
 * The 24 px bar at the bottom (S-ST-1/2). Left: a chip per provider with its highest usage ("Claude 82%"), amber from 80 %
 * and red from 100 %; a press opens every account's numbers. Right: Keep awake, which cycles on click and is applied by the
 * core (`PowerSink`), and "N working · M need you".
 */
export function StatusBar() {
  const t = useT();
  const api = useApi();
  const byKey = useUsage(s => s.byKey);
  const byId = useSessions(s => s.byId);
  const mode = useSettings(s => s.settings?.keep_awake) ?? "auto";
  const [open, setOpen] = useState<{ provider: Provider; anchor: HTMLElement } | null>(null);

  useEffect(() => {
    useUsage.getState().load().catch(e => console.error("could not read the usage", e));
  }, [api]);

  const chips = useMemo(() => providerChip(Object.values(byKey)), [byKey]);
  const counts = useMemo(() => sessionCounts(Object.values(byId)), [byId]);

  async function cycleAwake() {
    const current = useSettings.getState().settings?.keep_awake ?? "auto";
    try {
      // the store follows the answer, so the label changes even where `settings-changed` is not wired (a test, the bar alone)
      useSettings.getState().set(await api.settingsSet({ keep_awake: NEXT[current] }));
    } catch (e) {
      flash(errorText(e));
    }
  }

  return (
    <footer className="statusbar" role="contentinfo" aria-label={t("statusbar.label")}>
      <div className="slot" data-slot="left">
        {(["claude", "codex"] as const).map(provider => {
          const chip = chips.find(chip => chip.provider === provider);
          return (
          <button
            key={provider}
            type="button"
            className={`sbi ${chip?.level ?? ""}`}
            title={t("status.chipTip")}
            aria-haspopup="menu"
            aria-expanded={open?.provider === provider}
            aria-label={t("accounts.chipAria", { provider: t(`status.provider.${provider}`) })}
            onClick={e => {
              const anchor = e.currentTarget;
              setOpen(o => (o?.provider === provider ? null : { provider, anchor }));
            }}
          >
            {t(`status.provider.${provider}`)} {chip && <b>{chip.percent}%</b>}
          </button>
        ); })}
      </div>
      <div className="sp" />
      <div className="slot" data-slot="right">
        <button type="button" className="sbi" title={t("status.awakeTip")} onClick={() => void cycleAwake()}>
          <Icon name="zap" size={12} />
          {t(`status.awake.${mode}`)}
        </button>
        {counts.working + counts.needYou > 0 ? <span className="sbi static">{t("status.counts", counts)}</span> : null}
      </div>
      {open ? <UsagePopover provider={open.provider} anchor={open.anchor} onClose={() => setOpen(null)} /> : null}
    </footer>
  );
}
