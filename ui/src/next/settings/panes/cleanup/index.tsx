import { CopyErrorDetails, ErrorDetails, ErrorMessage } from "../../../../ui/ErrorState";
import { useEffect, useRef, useState } from "react";
import type { CleanupPreview } from "../../../../bindings/CleanupPreview";
import type { CleanupSettings } from "../../../../bindings/CleanupSettings";
import { formatDateTime, locales, useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, withErrorTitle, type DescribedError } from "../../../../ipc/errorText";
import { useSessions } from "../../../../state/sessions";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import { Tooltip } from "../../../../ui/Tooltip";
import { ActivityList } from "../../../../features/cleanup/ActivityList";
import { CandidateDialog } from "../../../../features/cleanup/CandidateDialog";
import { cleanupEnabled } from "../../../../features/cleanup/enabled";
import { formatSize } from "../../../../features/files/tree";
import type { PreferenceProps } from "../../../../features/settings/controls";
import { NumberField } from "../../../../features/settings/primitives/NumberField";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsPane } from "../../../../features/settings/registry";
import { useSettingsWriteError } from "../../saveSettings";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import "../../../../features/cleanup/cleanup.css";

/** S-SE-13: one operation at a time; block writes retain server-owned receipts and confirmation fields. */
export function CleanupSection({ visible }: PreferenceProps) {
  const api = useApi(), t = useT();
  const language = useUi(s => s.language);
  const writeError = useSettingsWriteError();
  const [cleanup, setCleanup] = useSettingsBlock("cleanup");
  const [preview, setPreview] = useState<CleanupPreview | null>(null);
  const [review, setReview] = useState<CleanupPreview | null>(null);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState<string | DescribedError>("");
  const [rulesChanged, setRulesChanged] = useState(false);
  const locked = useRef(true);
  const enabled = cleanupEnabled(cleanup);
  const needsConfirmation = rulesChanged || (enabled && cleanup.confirmed_rules_hash === null);
  const disabled = busy || review !== null;
  const lastRun = cleanup.runs[0];
  const refreshPending = useRef(false);
  const observedRuns = useRef(JSON.stringify(cleanup.runs));
  const [now, setNow] = useState(Date.now);
  const nextAt = preview?.next_run_at;
  const remaining = nextAt ? Date.parse(nextAt) - now : 0;
  const minutes = Math.ceil(remaining / 60000);
  const relative = remaining <= 0 ? t("settings.wc.due") : remaining < 60000 ? t("settings.wc.underMinute") : new Intl.RelativeTimeFormat(locales[language]).format(minutes < 60 ? minutes : minutes < 1440 ? Math.round(minutes / 60) : Math.round(minutes / 1440), minutes < 60 ? "minute" : minutes < 1440 ? "hour" : "day");
  const nextLabel = nextAt ? t("settings.wc.nextRun", { when: relative, at: formatDateTime(nextAt) }) : "";
  const lastWhen = lastRun ? formatDateTime(lastRun.at) : "";
  const lastRunLabel = t("settings.wc.lastRun", { when: lastWhen });
  const lastError = lastRun?.error ? describeError(lastRun.error) : null;
  const shownLastError = lastError ? withErrorTitle(lastError, t("settings.wc.runFailed", { when: lastWhen })) : null;
  const lastLabel = lastRun ? [
    shownLastError?.title,
    shownLastError === lastError ? lastRunLabel : null,
    lastRun.freed_bytes === null ? null : t("settings.wc.freed", { size: formatSize(lastRun.freed_bytes, language) }),
  ].filter(Boolean).join(" · ") : t("settings.wc.never");

  useEffect(() => {
    let live = true;
    const load = async () => {
      try {
        if (!useSessions.getState().loaded) await useSessions.getState().load(api);
        const next = await api.cleanupPreview();
        if (live) setPreview(next);
      } catch (e) { if (live) setError(describeError(e)); }
      finally { if (live) { locked.current = false; setBusy(false); } }
    };
    void load();
    return () => { live = false; };
  }, [api]);

  useEffect(() => {
    let live = true;
    const refresh = async () => {
      const time = Date.now();
      setNow(time);
      // A preview also updates the backend's confirmation snapshot: never scan over an open review.
      if (locked.current || review || (!refreshPending.current && (!nextAt || Date.parse(nextAt) > time))) return;
      refreshPending.current = false;
      locked.current = true; setBusy(true);
      try {
        const next = await api.cleanupPreview();
        if (live) setPreview(next);
      } catch (e) { if (live) setError(describeError(e)); }
      finally { if (live) { locked.current = false; setBusy(false); } }
    };
    const timer = window.setInterval(() => void refresh(), 30000);
    const unsubscribe = api.on("settings-changed", settings => {
      const runs = JSON.stringify(settings.cleanup.runs);
      if (runs === observedRuns.current) return;
      observedRuns.current = runs;
      refreshPending.current = true;
      void refresh();
    });
    return () => { live = false; window.clearInterval(timer); unsubscribe(); };
  }, [api, nextAt, review]);

  const perform = async (action: () => Promise<void>) => {
    if (locked.current) return;
    locked.current = true; setBusy(true); setError("");
    try { await action(); }
    catch (e) { setError(writeError(e)); }
    finally { locked.current = false; setBusy(false); }
  };
  const scan = async () => {
    setPreview(null);
    const next = await api.cleanupPreview();
    setPreview(next);
    return next;
  };
  const write = (patch: Partial<CleanupSettings>) => void perform(async () => {
    await setCleanup({ ...cleanup, ...patch });
    setRulesChanged(true);
    await scan();
  });
  // The master switch is not a rule: it never asks for a review, and the server keeps the review it has. Only the schedule changes.
  const writeEnabled = (next: boolean) => void perform(async () => {
    await setCleanup({ ...cleanup, enabled: next });
    await scan();
  });
  const openReview = () => void perform(async () => { setReview(await scan()); });
  const refreshSettings = async () => { useSettings.getState().set(await api.settingsGet()); };
  const keep = (id: string) => void perform(async () => {
    await setCleanup({ ...cleanup, pinned: [...new Set([...cleanup.pinned, id])] });
    setRulesChanged(true);
    // Never add newly eligible worktrees to the already reviewed removal list.
    const next = await scan();
    const shown = new Set(review?.remove.map(c => c.session_id));
    setReview({ ...next, remove: next.remove.filter(c => shown.has(c.session_id)) });
  });
  const confirm = () => void perform(async () => {
    // Refresh the backend's confirmation snapshot, but stop if the list grew since the dialog opened.
    const next = await scan();
    const shown = new Set(review?.remove.map(c => c.session_id));
    if (next.remove.some(c => !shown.has(c.session_id))) { setReview(next); return; }
    await api.cleanupConfirmRules();
    await refreshSettings();
    setRulesChanged(false);
    setReview(null);
  });
  const run = () => void perform(async () => {
    if (!review?.remove.length) return;
    await api.cleanupRun(review.remove.map(c => c.session_id));
    await refreshSettings();
    await useSessions.getState().load(api);
    setReview(await scan());
  });

  return <>
    {/* One group, rows like every other pane: status and the review action, then the rule-change notice (UI review G1 02:06). */}
    {/* One row: the status, or while rules await review the notice with a single primary action (UI review 02:21). */}
    {(visible("cleanup.status") || needsConfirmation) && <SettingsGroup>
      <SettingsRow id="cleanup.status" label={t(!enabled ? "settings.wc.off" : needsConfirmation ? "settings.wc.paused" : "settings.wc.on")} description={needsConfirmation ? t("settings.wc.notice") : busy ? t("settings.wc.checking") : preview ? (preview.remove.length ? t("settings.wc.count", { count: preview.remove.length }) : t("settings.wc.none")) : undefined} hint={<span className="cleanup-status">
        <Tooltip content={lastLabel}><span className={`cleanup-status-line${lastRun?.error ? " settings-error" : ""}`} role={lastRun?.error ? "status" : undefined} aria-label={lastLabel}>{lastRun?.error && <Icon name="alert" size={14} />}{lastLabel}</span></Tooltip>
        {!busy && nextAt && <Tooltip content={nextLabel}><span className="cleanup-status-line" aria-label={nextLabel}>{nextLabel}</span></Tooltip>}
      </span>}>
        <button type="button" className={`btn btn-sm ${needsConfirmation ? "btn-default" : "btn-outline"}`} disabled={disabled} onClick={openReview}>{t("settings.wc.review")}</button>
        {shownLastError && <><ErrorDetails detail={shownLastError.detail} /><CopyErrorDetails error={shownLastError} /></>}
      </SettingsRow>
    </SettingsGroup>}
    {error && !review && <div className="settings-error" role="alert"><Icon name="alert" size={14} /><ErrorMessage error={error} /></div>}
    <SettingsGroup title={t("settings.wc.rules")} description={t("settings.wc.branchNote")}>
      {visible("cleanup.enabled") && <SettingsRow id="cleanup.enabled" label={t("settings.look18.cleanupSwitch")} description={t("settings.look18.cleanupSwitchDescription")} hint={!enabled && (cleanup.merged || cleanup.unchanged || cleanup.inactive) ? t("settings.look18.cleanupPaused") : undefined}>
        <Switch id="cleanup.enabled" checked={enabled} disabled={disabled} onCheckedChange={writeEnabled} />
      </SettingsRow>}
      {(["merged", "unchanged", "inactive"] as const).map(rule => {
        const match = cleanup[rule] ? busy ? t("settings.wc.checking") : preview ? t("settings.wc.matches", { count: preview.remove.filter(c => c.reasons.includes(rule)).length }) : undefined : undefined;
        const hintId = `cleanup.${rule}.matches`;
        return visible(`cleanup.${rule}`) && <SettingsRow key={rule} id={`cleanup.${rule}`} label={t(`settings.wc.${rule}`)} description={t(`settings.wc.${rule}Description`, { count: cleanup.inactive_days })} hint={match == null ? undefined : <span id={hintId} className="cleanup-match">{match}</span>}>
          <Switch id={`cleanup.${rule}`} aria-describedby={match == null ? undefined : hintId} checked={cleanup[rule]} disabled={disabled} onCheckedChange={value => write({ [rule]: value })} />
        </SettingsRow>;
      })}
      {cleanup.inactive && visible("cleanup.inactive_days") && <NumberField id="cleanup.inactive_days" label={t("settings.wc.days")} description={t("settings.wc.daysDescription")} value={cleanup.inactive_days} min={1} max={3650} integer suffix={t("settings.wc.daysUnit")} disabled={disabled} onChange={inactive_days => write({ inactive_days })} />}
    </SettingsGroup>
    {visible("cleanup.keep_when") && <SettingsGroup title={t("settings.wc.protection")} description={t("settings.wc.alwaysKept")}>
      <SettingsRow id="cleanup.keep_when" label={t("settings.wc.keepWhen")} description={t("settings.wc.keepDescription")}>
        <Segmented label={t("settings.wc.keepWhen")} value={cleanup.keep_when} disabled={disabled} options={[
          { value: "uncommitted", label: t("settings.wc.keepUncommitted") },
          { value: "any_local_files", label: t("settings.wc.keepLocal") },
        ]} onChange={keep_when => write({ keep_when })} />
      </SettingsRow>
    </SettingsGroup>}
    {visible("cleanup.activity") && <div data-settings-row data-row="cleanup.activity" data-settings-section="cleanup.activity" data-settings-search-title={t("settings.wc.activity")}><SettingsGroup title={t("settings.wc.activity")} description={t("settings.wc.activityDescription")}><ActivityList runs={cleanup.runs} /></SettingsGroup></div>}
    {review && <CandidateDialog preview={review} busy={busy} error={error} needsConfirmation={needsConfirmation} onKeep={keep} onRun={run} onConfirm={confirm} onClose={() => setReview(null)} />}
  </>;
}

export const pane = {
  id: "cleanup", group: "git", icon: "trash", order: 1,
  titleKey: "settings.wc.title", descKey: "settings.wc.description",
  entries: [
    { id: "cleanup.status", titleKey: "settings.wc.review", descKey: "settings.wc.description", keywords: ["cleanup", "clean up now", "dọn dẹp", "xem lại", "worktree"] },
    { id: "cleanup.enabled", titleKey: "settings.look18.cleanupSwitch", descKey: "settings.look18.cleanupSwitchDescription", keywords: ["automatic", "auto", "schedule", "pause", "tự động", "tạm dừng", "tắt", "bật"] },
    { id: "cleanup.merged", titleKey: "settings.wc.merged", descKey: "settings.wc.mergedDescription", keywords: ["merged", "gộp"] },
    { id: "cleanup.unchanged", titleKey: "settings.wc.unchanged", descKey: "settings.wc.unchangedDescription", keywords: ["unchanged", "không thay đổi"] },
    { id: "cleanup.inactive", titleKey: "settings.wc.inactive", descKey: "settings.wc.inactiveDescription", keywords: ["inactive", "days", "ngày", "không hoạt động"] },
    { id: "cleanup.keep_when", titleKey: "settings.wc.protection", descKey: "settings.wc.keepDescription", keywords: ["protection", "ignored", ".env", "pinned", "bảo vệ", "ghim"] },
    { id: "cleanup.activity", titleKey: "settings.wc.activity", descKey: "settings.wc.activityDescription", keywords: ["activity", "history", "runs", "lịch sử"] },
  ],
  Component: CleanupSection,
} satisfies SettingsPane;
