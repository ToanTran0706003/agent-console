import { useContext, useEffect, useRef, useState } from "react";
import type { BackgroundFit } from "../../bindings/BackgroundFit";
import type { BackgroundSettings as BackgroundBlock } from "../../bindings/BackgroundSettings";
import { t as translate, useT } from "../../i18n";
import { requireSettingsOnline, SettingsWriteMode, useSettingsWriteError } from "../../next/settings/saveSettings";
import { backgroundErrorTitleKey, isBackgroundError } from "../../ipc/backgroundError";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { composing } from "../../ui/hotkeys";
import { Switch } from "../../ui/Switch";
import { flash } from "../../ui/flash";
import { formatSize } from "../files/tree";
import type { PreferenceProps } from "../../next/SettingsFields";
import { Segmented } from "../../next/settings/primitives/Segmented";
import { SettingsRow } from "../../next/settings/primitives/SettingsRow";
import { useSettingsBlock } from "../../next/settings/useSettingsBlock";
import "./background-settings.css";
import { dropFirstFrame, firstFrame } from "./firstFrame";
import { needsReadabilityHint, plateAlpha } from "./transparency";
import { useBackgroundPreview } from "./preview";

/**
 * The fields the user owns. The other six (file, source_name, animated, width, height, bytes) belong to the import and
 * clear commands: they are never edited here, only echoed back from the stored block (spec 3.1, `Partial<Choices>` keeps
 * a patch from carrying them).
 */
type Choices = Pick<BackgroundBlock, "fit" | "dim" | "panel_transparency" | "blur" | "paused" | "pause_inactive">;
const FITS: readonly BackgroundFit[] = ["cover", "contain", "tile", "center"];
const MB = 1048576;
const oneDecimal = (n: number) => Math.round(n * 10) / 10;

/** The translated title of a refused import, with the numbers the core measured (spec 1.4: width and height as strings, sizes rounded). */
function failureText(e: unknown): string | DescribedError {
  if (!isBackgroundError(e)) return describeError(e);
  const { kind, message, limit, actual, width, height } = e;
  const title = backgroundErrorTitleKey(kind);
  if (kind === "too_big" && limit !== null && actual !== null) return translate(title, { actual: oneDecimal(actual / MB), limit: oneDecimal(limit / MB) });
  if (kind === "too_many_pixels" && limit !== null && actual !== null && width !== null && height !== null) {
    return translate(title, { width: String(width), height: String(height), actual: oneDecimal(actual / 1e6), limit: oneDecimal(limit / 1e6) });
  }
  if (kind === "io" || kind === "save") return { code: null, title: translate(`error.background.${kind}`), detail: message };
  if (kind === "too_big" || kind === "too_many_pixels") return { code: null, title: translate("error.background.unknown"), detail: message };
  return translate(title);
}

/** A media query that follows the system while Settings is open. */
function useMedia(query: string): boolean {
  const [matches, setMatches] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const media = window.matchMedia(query);
    const update = () => setMatches(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [query]);
  return matches;
}

/** The still first frame of an animated file (never the moving image in Settings); `null` until it is ready or when it cannot be made. */
function useStill(file: string, animated: boolean, url: string): string | null {
  const [still, setStill] = useState<{ file: string; url: string | null } | null>(null);
  useEffect(() => {
    if (!file || !animated) { dropFirstFrame(); return; }
    let live = true;
    void firstFrame(file, url).then(objectUrl => { if (live) setStill({ file, url: objectUrl }); });
    return () => { live = false; };
  }, [file, animated, url]);
  return animated && still?.file === file ? still.url : null;
}

function Thumbnail({ file, animated, url, failed, onFail }: { file: string; animated: boolean; url: string; failed: boolean; onFail: () => void }) {
  const t = useT();
  const still = useStill(file, animated, url);
  const src = !file || failed ? null : animated ? still : url;
  return <div className="bg-thumb">
    {src ? <img src={src} alt={t("settings.bg.previewAlt")} decoding="async" onError={animated ? undefined : onFail} /> : <Icon name="image" size={20} />}
  </div>;
}

export function BackgroundSettings({ visible, errors }: PreferenceProps) {
  const t = useT();
  const api = useApi();
  const language = useUi(s => s.language);
  const nextUi = useContext(SettingsWriteMode);
  const writeError = useSettingsWriteError();
  const [block, setBlock] = useSettingsBlock("background");
  const [rowErrors, setRowErrors] = useState<Record<string, DescribedError | string>>({});
  const [failure, setFailure] = useState<{ error: unknown; retry: boolean } | null>(null);
  const [busy, setBusy] = useState<"import" | "remove" | null>(null);
  const [undecodable, setUndecodable] = useState("");
  const [dim, setDim] = useState(block.dim);
  const [panel, setPanel] = useState(block.panel_transparency);
  const panelDraft = useRef(block.panel_transparency);
  const panelCommitted = useRef(block.panel_transparency);
  const panelSaving = useRef(0);
  const pending = useRef(Promise.resolve(true));
  const picking = useRef(false);
  const refocus = useRef(false);
  // Fade, for the callbacks that finish after a render: what the slider shows, the newest value handed to a save (or taken from the store), the saves not answered yet.
  const draft = useRef(block.dim);
  const committed = useRef(block.dim);
  const saving = useRef(0);
  const mounted = useRef(true);
  const imageRef = useRef<HTMLDivElement>(null);
  const chooseRef = useRef<HTMLButtonElement>(null);
  const reducedMotion = useMedia("(prefers-reduced-motion: reduce)");
  const highContrast = useMedia("(forced-colors: active)");
  const has = block.file !== "";
  const url = has ? api.backgroundUrl(block.file) : "";
  const decodeFailed = has && undecodable === block.file;

  const preview = (value: number) => {
    draft.current = value;
    setDim(value);
    if (mounted.current) useBackgroundPreview.setState({ dim: value });
  };
  // Show what is stored once nothing newer is on its way. A drag that is not saved yet, or a save that is not answered yet, is the
  // user's last word: the reply to an older save, or a change made elsewhere, must not undo it (it is taken when they settle).
  const settle = () => {
    if (saving.current > 0) return;
    const stored = useSettings.getState().settings?.background.dim ?? committed.current;
    if (draft.current !== committed.current && (!nextUi || draft.current !== stored)) return;
    committed.current = stored;
    if (stored !== draft.current) { draft.current = stored; setDim(stored); }
    if (mounted.current) useBackgroundPreview.setState({ dim: null });
  };
  useEffect(settle, [block.dim]);
  const previewPanel = (value: number) => {
    const points = 100 - plateAlpha(100, value);
    panelDraft.current = points;
    setPanel(points);
    if (mounted.current) useBackgroundPreview.setState({ panel: points });
  };
  const settlePanel = () => {
    if (panelSaving.current > 0) return;
    const stored = useSettings.getState().settings?.background.panel_transparency ?? panelCommitted.current;
    if (panelDraft.current !== panelCommitted.current && (!nextUi || panelDraft.current !== stored)) return;
    panelCommitted.current = stored;
    if (stored !== panelDraft.current) { panelDraft.current = stored; setPanel(stored); }
    if (mounted.current) useBackgroundPreview.setState({ panel: null });
  };
  useEffect(settlePanel, [block.panel_transparency]);
  // Going away mid-drag restores the layer's stored values. Late saves cannot recreate this pane's preview.
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      useBackgroundPreview.setState({ dim: null, panel: null });
    };
  }, []);
  // The buttons are disabled while they work and Remove goes away with the picture, so the focus comes back to Choose. Not when the
  // user moved on meanwhile (to Fit, to Fade...): only a focus that was lost, or is still on a button of this row, comes back.
  useEffect(() => {
    if (busy !== null || !refocus.current) return;
    refocus.current = false;
    const active = document.activeElement;
    if (!active || active === document.body || imageRef.current?.contains(active)) chooseRef.current?.focus();
  }, [busy, block.file]);

  // One write at a time, each merged into the latest complete block: a patch carries all 12 keys and the six that are not
  // the user's are the stored ones (the core restores them anyway, spec 3.1).
  const write = (id: string, patch: Partial<Choices>) => {
    const next = pending.current.then(async () => {
      try {
        await setBlock({ ...(useSettings.getState().settings?.background ?? block), ...patch });
        setRowErrors(previous => ({ ...previous, [id]: "" }));
        return true;
      } catch (e) {
        setRowErrors(previous => ({ ...previous, [id]: writeError(e) }));
        return false;
      }
    });
    pending.current = next;
    return next;
  };
  const rowError = (id: string) => rowErrors[id] || errors[id];

  async function choose() {
    if (picking.current || busy) return;
    picking.current = true;
    refocus.current = !!imageRef.current?.contains(document.activeElement);
    try {
      if (nextUi) requireSettingsOnline();
      const path = await api.pickImage();
      if (path === null) { refocus.current = false; return; } // a cancelled dialog changes nothing and says nothing
      setFailure(null);
      setBusy("import");
      if (nextUi) requireSettingsOnline();
      useSettings.getState().set(await api.backgroundImport(path));
      flash(t("settings.bg.set"), { kind: "success" });
    } catch (e) {
      setFailure({ error: e, retry: true });
    } finally {
      picking.current = false;
      setBusy(null);
    }
  }

  async function remove() {
    if (busy) return;
    refocus.current = !!imageRef.current?.contains(document.activeElement);
    setFailure(null);
    setBusy("remove");
    try {
      if (nextUi) requireSettingsOnline();
      useSettings.getState().set(await api.backgroundClear());
      dropFirstFrame();
      flash(t("settings.bg.removed"), { kind: "success" });
    } catch (e) {
      setFailure({ error: e, retry: false });
    } finally {
      setBusy(null);
    }
  }

  const changedElsewhere = (stored: number, base: number, edited: number, saves: number) =>
    nextUi && saves === 0 && edited !== base && stored !== base && stored !== edited;
  const dimConflict = changedElsewhere(block.dim, committed.current, dim, saving.current);
  const panelConflict = changedElsewhere(block.panel_transparency, panelCommitted.current, panel, panelSaving.current);
  const commitDim = () => {
    if (dimConflict) return;
    const value = draft.current;
    if (value === committed.current) return;
    const previous = committed.current;
    committed.current = value;
    saving.current++;
    void write("background.dim", { dim: value }).then(ok => {
      saving.current--;
      if (!ok && saving.current === 0) {
        // Keep the saved baseline so the rejected value can be retried.
        committed.current = useSettings.getState().settings?.background.dim ?? previous;
        if (!nextUi && draft.current === value) preview(committed.current);
      }
      settle();
    });
  };

  const commitPanel = () => {
    if (panelConflict) return;
    const value = panelDraft.current;
    if (value === panelCommitted.current) return;
    const previous = panelCommitted.current;
    panelCommitted.current = value;
    panelSaving.current++;
    void write("background.panel", { panel_transparency: value }).then(ok => {
      panelSaving.current--;
      if (!ok && panelSaving.current === 0) {
        panelCommitted.current = useSettings.getState().settings?.background.panel_transparency ?? previous;
        if (!nextUi && panelDraft.current === value) previewPanel(panelCommitted.current);
      }
      settlePanel();
    });
  };

  const resetRange = (event: React.KeyboardEvent, field: "dim" | "panel_transparency") => {
    if (!nextUi || event.key !== "Escape" || composing(event)) return;
    const stored = useSettings.getState().settings?.background ?? block;
    if (field === "dim") {
      if (draft.current === stored.dim || saving.current > 0) return;
      committed.current = stored.dim;
      preview(stored.dim);
      settle();
    } else {
      if (panelDraft.current === stored.panel_transparency || panelSaving.current > 0) return;
      panelCommitted.current = stored.panel_transparency;
      previewPanel(stored.panel_transparency);
      settlePanel();
    }
    event.preventDefault();
    setRowErrors(previous => ({ ...previous, [field === "dim" ? "background.dim" : "background.panel"]: "" }));
  };
  const importError = failure && (nextUi && !isBackgroundError(failure.error) ? writeError(failure.error) : failureText(failure.error));
  const imageError = importError || (decodeFailed ? t("settings.bg.error.decode") : "") || rowError("background.image");
  const retry = !!failure?.retry || decodeFailed;
  const importing = busy === "import";
  const hints = [!has && t("settings.bg.limits"), has && block.animated && t("settings.bg.flash"), highContrast && t("settings.bg.highContrast")].filter((line): line is string => !!line);
  const info = t(block.animated ? "settings.bg.infoAnimated" : "settings.bg.info", {
    name: block.source_name, width: String(block.width), height: String(block.height), size: formatSize(block.bytes, language),
  });

  return <>
    {visible("background.image") && <SettingsRow id="background.image" label={t("settings.bg.image")} description={t("settings.bg.imageDescription")} error={imageError || undefined}
      hint={hints.length ? <>{hints.map(line => <span key={line} className="bg-hint-line">{line}</span>)}</> : undefined}>
      <div className="bg-image" ref={imageRef}>
        <div className="bg-image-main">
          <Thumbnail file={block.file} animated={block.animated} url={url} failed={decodeFailed} onFail={() => setUndecodable(block.file)} />
          <div className="bg-actions">
            <button ref={chooseRef} type="button" className="btn btn-outline btn-sm bg-choose" disabled={busy !== null} aria-busy={importing || undefined} onClick={() => void choose()}>
              {importing ? t("settings.bg.importing") : retry ? t("settings.bg.chooseAnother") : t("settings.bg.choose")}
            </button>
            {has && <button type="button" className="btn btn-ghost btn-sm bg-remove" disabled={busy !== null} onClick={() => void remove()}>
              <Icon name="trash" />{t("settings.bg.remove")}
            </button>}
          </div>
        </div>
        {has && <p className="bg-info" role="status">{info}</p>}
      </div>
    </SettingsRow>}
    {has && visible("background.fit") && <SettingsRow id="background.fit" label={t("settings.bg.fit")} description={t("settings.bg.fitDescription")} error={rowError("background.fit")}>
      <Segmented label={t("settings.bg.fit")} value={block.fit} options={FITS.map(value => ({ value, label: t(`settings.bg.fit.${value}`) }))} onChange={fit => void write("background.fit", { fit })} />
    </SettingsRow>}
    {has && visible("background.dim") && <SettingsRow id="background.dim" label={t("settings.bg.dim")} description={t("settings.bg.dimDescription")} error={dimConflict ? t("next.settings.conflict") : rowError("background.dim")}>
      <input id="background.dim" className="bg-slider" type="range" min={0} max={80} step={1} value={dim} aria-valuetext={`${dim}%`}
        data-local-escape={nextUi && dim !== block.dim ? "" : undefined} onKeyDown={e => resetRange(e, "dim")}
        onChange={e => preview(Number(e.target.value))} onPointerUp={commitDim} onKeyUp={commitDim} onBlur={commitDim} />
      <output className="bg-slider-value" htmlFor="background.dim">{dim}%</output>
    </SettingsRow>}
    {has && visible("background.panel") && <SettingsRow id="background.panel" label={t("settings.bg.panel")} description={t("settings.bg.panelDescription")} error={panelConflict ? t("next.settings.conflict") : rowError("background.panel")}
      hint={needsReadabilityHint(panel) ? <span role="status" className="bg-warning"><Icon name="alert" size={12} />{t("settings.bg.panelWarning")}</span> : undefined}>
      <input id="background.panel" className="bg-slider" type="range" min={0} max={30} step={1} value={panel} aria-valuetext={`${panel}%`}
        data-local-escape={nextUi && panel !== block.panel_transparency ? "" : undefined} onKeyDown={e => resetRange(e, "panel_transparency")}
        onChange={e => previewPanel(Number(e.target.value))} onPointerUp={commitPanel} onKeyUp={commitPanel} onBlur={commitPanel} />
      <output className="bg-slider-value" htmlFor="background.panel" aria-hidden="true">{panel}%</output>
    </SettingsRow>}
    {has && visible("background.blur") && <SettingsRow id="background.blur" label={t("settings.bg.blur")} description={t("settings.bg.blurDescription")} hint={block.animated ? t("settings.bg.blurUnavailable") : undefined} error={rowError("background.blur")}>
      <Switch id="background.blur" aria-label={t("settings.bg.blur")} checked={!block.animated && block.blur} disabled={block.animated} onCheckedChange={blur => void write("background.blur", { blur })} />
    </SettingsRow>}
    {has && block.animated && visible("background.paused") && <SettingsRow id="background.paused" label={t("settings.bg.paused")} description={t("settings.bg.pausedDescription")} hint={reducedMotion ? t("settings.bg.reducedMotion") : undefined} error={rowError("background.paused")}>
      <Switch id="background.paused" aria-label={t("settings.bg.paused")} checked={block.paused} onCheckedChange={paused => void write("background.paused", { paused })} />
    </SettingsRow>}
    {has && block.animated && visible("background.pauseInactive") && <SettingsRow id="background.pauseInactive" label={t("settings.bg.pauseInactive")} description={t("settings.bg.pauseInactiveDescription")} error={rowError("background.pauseInactive")}>
      <Switch id="background.pauseInactive" aria-label={t("settings.bg.pauseInactive")} checked={block.pause_inactive} onCheckedChange={pause_inactive => void write("background.pauseInactive", { pause_inactive })} />
    </SettingsRow>}
  </>;
}
