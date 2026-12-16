import { useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { FontInfo } from "../../bindings/FontInfo";
import type { Api } from "../../ipc/api";
import { useApi } from "../../ipc/context";
import type { DescribedError } from "../../ipc/errorText";
import { SettingsWriteMode, useSettingsWriteError } from "../../next/settings/saveSettings";
import { useSettingDraft } from "../../next/settings/useSettingDraft";
import { useT } from "../../i18n";
import { composing } from "../../ui/hotkeys";
import { ErrorMessage } from "../../ui/ErrorState";
import { Switch } from "../../ui/Switch";
import { BUNDLED, fontStack, groupFonts, rowHeightPx, type FontKind } from "./fontStack";
import "./fonts.css";

const lists = new WeakMap<Api, Promise<FontInfo[]>>();
function installedFonts(api: Api): Promise<FontInfo[]> {
  let list = lists.get(api);
  if (!list) {
    list = api.fontsInstalled().catch(error => { lists.delete(api); throw error; });
    lists.set(api, list);
  }
  return list;
}

export function FontPicker({ id, label, kind, value, size, lineHeight, onCommit }: {
  id: string; label: string; kind: FontKind; value: string; size: number; lineHeight: number; onCommit(value: string): unknown;
}) {
  const t = useT();
  const api = useApi();
  const listId = useId();
  const root = useRef<HTMLDivElement>(null);
  const anchor = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const nextUi = useContext(SettingsWriteMode);
  const writeError = useSettingsWriteError();
  const saved = useRef(value);
  const saving = useRef(false);
  const displayed = value || (kind === "ui" ? BUNDLED.ui : "");
  const { draft, setDraft, conflict, reset, commit: saveDraft } = useSettingDraft(displayed, nextUi);
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const [showAll, setShowAll] = useState(false);
  const [fonts, setFonts] = useState<FontInfo[] | null>(null);
  const [listError, setListError] = useState(false);
  const [saveError, setSaveError] = useState<string | DescribedError | null>(null);
  const [pending, setPending] = useState(false);
  const [fontLoadVersion, setFontLoadVersion] = useState(0);
  useEffect(() => { saved.current = value; }, [value]);
  useEffect(() => {
    if (!open) return;
    let live = true;
    setListError(false);
    void installedFonts(api).then(list => { if (live) setFonts(list); }, () => { if (live) setListError(true); });
    return () => { live = false; };
  }, [api, open]);
  const groups = groupFonts(fonts ?? [], kind, showAll, query);
  const options = [...groups.full, ...groups.missing];
  const highlighted = open && active >= 0 ? options[active] : undefined;
  useEffect(() => {
    if (open && active >= 0) document.getElementById(`${listId}-${active}`)?.scrollIntoView?.({ block: "nearest" });
  }, [open, active, listId]);
  const previewName = highlighted?.family ?? value;
  const stack = fontStack(previewName, kind);
  useEffect(() => {
    if (kind !== "terminal") return;
    let live = true;
    void document.fonts?.load(`${size}px ${stack}`, "WẪ").then(() => {
      if (live) setFontLoadVersion(version => version + 1);
    }).catch(() => {});
    return () => { live = false; };
  }, [kind, size, stack]);
  const measured = useMemo(() => {
    if (kind !== "terminal" || typeof OffscreenCanvas === "undefined") return size * 1.32;
    const context = new OffscreenCanvas(1, 1).getContext("2d");
    if (!context) return size * 1.32;
    context.font = `${size}px ${stack}`;
    const metrics = context.measureText("W");
    const height = metrics.fontBoundingBoxAscent + metrics.fontBoundingBoxDescent;
    return Number.isFinite(height) && height > 0 ? height : size * 1.32;
  }, [kind, size, stack, fontLoadVersion]);
  // ponytail: placement mirrors ui/Menu.tsx; keep the rules aligned until a shared anchored popup is needed.
  useLayoutEffect(() => {
    if (!open) return;
    const el = list.current!;
    const field = anchor.current!;
    function position() {
      const rect = field.getBoundingClientRect();
      el.style.width = `${Math.min(rect.width, Math.max(0, window.innerWidth - 16))}px`;
      const below = window.innerHeight - rect.bottom - 4 - 8;
      const aboveSpace = rect.top - 4 - 8;
      const desiredHeight = Math.min(240, Math.max(el.scrollHeight, el.offsetHeight));
      const above = below < desiredHeight && aboveSpace > below;
      el.style.maxHeight = `${Math.max(0, Math.min(240, above ? aboveSpace : below))}px`;
      const y = above ? rect.top - el.offsetHeight - 4 : rect.bottom + 4;
      el.style.left = `${Math.max(8, Math.min(rect.left, window.innerWidth - el.offsetWidth - 8))}px`;
      el.style.top = `${Math.max(8, Math.min(y, window.innerHeight - el.offsetHeight - 8))}px`;
    }
    position();
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(position);
    observer?.observe(el);
    observer?.observe(field);
    return () => {
      window.removeEventListener("resize", position);
      window.removeEventListener("scroll", position, true);
      observer?.disconnect();
    };
  });
  const chosen = fonts?.find(font => font.family.toLowerCase() === (value || BUNDLED[kind]).toLowerCase());
  const bundled = (value || BUNDLED[kind]).toLowerCase() === BUNDLED[kind].toLowerCase();
  const hint = !bundled && chosen?.vietnamese === false ? t("settings.look23.lacksMarks", { fallback: BUNDLED[kind] })
    : !bundled && fonts && !chosen && value ? t("settings.look23.notInstalled", { name: value, fallback: BUNDLED[kind] }) : null;
  const commit = async (text: string, selected = false) => {
    if (saving.current || conflict) return;
    const trimmed = text.trim();
    const next = kind === "ui" && trimmed.toLowerCase() === BUNDLED.ui.toLowerCase() ? "" : trimmed;
    setOpen(false);
    setActive(-1);
    if ((!selected || nextUi) && next === saved.current) return;
    saving.current = true;
    setPending(true);
    const displayName = next || (kind === "ui" ? BUNDLED.ui : "");
    const save = async () => {
      if (await onCommit(next) === false) return false;
      saved.current = next;
      setDraft(displayName);
      setSaveError(null);
      return true;
    };
    try {
      if (nextUi && displayName !== displayed) await saveDraft(displayName, save);
      else await save();
    } catch (error) { setSaveError(writeError(error)); }
    finally { saving.current = false; setPending(false); }
  };
  const error = conflict ? t("next.settings.conflict") : saveError;
  let optionIndex = 0;
  return <div className="font-picker" ref={root} data-local-escape={open || draft !== displayed ? "" : undefined}
    onBlur={event => {
      const next = event.relatedTarget as Node | null;
      if (!root.current?.contains(next) && !list.current?.contains(next)) void commit(draft);
    }}>
    <div className="font-picker-anchor" ref={anchor}>
    <div className="font-picker-field">
      <input ref={input} id={id} className="input" role="combobox" aria-label={label} aria-autocomplete="list"
        aria-expanded={open} aria-controls={open ? listId : undefined} aria-activedescendant={highlighted ? `${listId}-${active}` : undefined}
        aria-describedby={hint ? `${listId}-hint` : undefined} aria-busy={pending} readOnly={pending}
        placeholder={t("settings.look23.placeholder")} value={draft}
        onFocus={() => { setQuery(""); setOpen(true); }}
        onClick={() => { if (!open) { setQuery(""); setOpen(true); } }}
        onChange={event => { setDraft(event.target.value); setQuery(event.target.value); setActive(-1); setOpen(true); }}
        onKeyDown={event => {
          if (composing(event)) return;
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            setOpen(true);
            setActive(index => {
              if (!options.length) return -1;
              if (index < 0) return event.key === "ArrowDown" ? 0 : options.length - 1;
              return (index + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length;
            });
          } else if (event.key === "Enter") {
            event.preventDefault();
            void commit(highlighted?.family ?? draft, !!highlighted);
          } else if (event.key === "Escape" && (open || draft !== displayed)) {
            event.preventDefault(); event.stopPropagation();
            setOpen(false); setActive(-1); setQuery(""); reset(); setSaveError(null);
          }
        }} />
      {kind === "terminal" && <label className="font-picker-all"><Switch aria-label={t("settings.look23.showAll")} checked={showAll} onCheckedChange={next => { setShowAll(next); setActive(-1); }} />{t("settings.look23.showAll")}</label>}
    </div>
    {listError && <p className="settings-error" role="alert">{t("settings.look23.listError")}</p>}
    </div>
    {open && createPortal(<div ref={list} className="font-picker-list" id={listId} role="listbox" aria-label={label}
      onMouseDown={event => event.preventDefault()}>
      {(["full", "missing"] as const).map(group => groups[group].length > 0 && <div key={group} role="group" aria-label={t(`settings.look23.${group}`)}>
        <div className="font-picker-heading" aria-hidden="true">{t(`settings.look23.${group}`)}</div>
        {groups[group].map(font => {
          const index = optionIndex++;
          return <div key={font.family} role="option" id={`${listId}-${index}`} aria-selected={active === index}
            className="font-picker-option" onMouseDown={event => event.preventDefault()} onMouseEnter={() => setActive(index)}
            onClick={() => { void commit(font.family, true); input.current?.focus(); }}>
            <span>{font.family}</span>{font.family === BUNDLED[kind] && <span className="font-picker-tag">{t("settings.look23.bundled")}</span>}
          </div>;
        })}
      </div>)}
      {!options.length && <div className="font-picker-heading">{t("settings.look23.noMatch")}</div>}
    </div>, document.body)}
    {error && <div className="settings-error" role="alert"><ErrorMessage error={error} /></div>}
    {hint && <p id={`${listId}-hint`} className="settings-description">{hint}</p>}
    <div className="font-picker-preview" role="region" aria-label={t("settings.look23.preview")}
      style={{ fontFamily: stack, ...(kind === "terminal" ? { fontSize: `${size}px`, lineHeight: `${rowHeightPx(measured, lineHeight)}px` } : {}) }}>
      <div>{t("settings.look23.sampleMarks")}</div><div>{t("settings.look23.sampleCode")}</div>
    </div>
  </div>;
}
