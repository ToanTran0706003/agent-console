import { useEffect, useId, useMemo, useRef, useState } from "react";
import type { FontInfo } from "../../bindings/FontInfo";
import type { Api } from "../../ipc/api";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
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
  const input = useRef<HTMLInputElement>(null);
  const saved = useRef(value);
  const saving = useRef(false);
  const [draft, setDraft] = useState(value || (kind === "ui" ? BUNDLED.ui : ""));
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const [showAll, setShowAll] = useState(false);
  const [fonts, setFonts] = useState<FontInfo[] | null>(null);
  const [listError, setListError] = useState(false);
  const [saveError, setSaveError] = useState<DescribedError | null>(null);
  const [pending, setPending] = useState(false);
  const displayed = value || (kind === "ui" ? BUNDLED.ui : "");
  useEffect(() => { saved.current = value; setDraft(displayed); }, [value, displayed]);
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
  const measured = useMemo(() => {
    if (kind !== "terminal" || typeof OffscreenCanvas === "undefined") return size * 1.32;
    const context = new OffscreenCanvas(1, 1).getContext("2d");
    if (!context) return size * 1.32;
    context.font = `${size}px ${stack}`;
    const metrics = context.measureText("W");
    const height = metrics.fontBoundingBoxAscent + metrics.fontBoundingBoxDescent;
    return Number.isFinite(height) && height > 0 ? height : size * 1.32;
  }, [kind, size, stack]);
  const chosen = fonts?.find(font => font.family.toLowerCase() === (value || BUNDLED[kind]).toLowerCase());
  const bundled = (value || BUNDLED[kind]).toLowerCase() === BUNDLED[kind].toLowerCase();
  const hint = !bundled && chosen?.vietnamese === false ? t("settings.look23.lacksMarks", { fallback: BUNDLED[kind] })
    : !bundled && fonts && !chosen && value ? t("settings.look23.notInstalled", { name: value, fallback: BUNDLED[kind] }) : null;
  const commit = async (text: string, selected = false) => {
    if (saving.current) return;
    const trimmed = text.trim();
    const next = kind === "ui" && trimmed.toLowerCase() === BUNDLED.ui.toLowerCase() ? "" : trimmed;
    setOpen(false);
    setActive(-1);
    if (!selected && next === saved.current) return;
    saving.current = true;
    setPending(true);
    try {
      if (await onCommit(next) !== false) {
        saved.current = next;
        setDraft(next || (kind === "ui" ? BUNDLED.ui : ""));
        setSaveError(null);
      }
    } catch (error) { setSaveError(describeError(error)); }
    finally { saving.current = false; setPending(false); }
  };
  let optionIndex = 0;
  return <div className="font-picker" ref={root} data-local-escape={open || draft !== displayed ? "" : undefined}
    onBlur={event => { if (!root.current?.contains(event.relatedTarget as Node | null)) void commit(draft); }}>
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
            setOpen(false); setActive(-1); setQuery(""); setDraft(displayed);
          }
        }} />
      {kind === "terminal" && <label className="font-picker-all"><Switch aria-label={t("settings.look23.showAll")} checked={showAll} onCheckedChange={next => { setShowAll(next); setActive(-1); }} />{t("settings.look23.showAll")}</label>}
    </div>
    {open && <div className="font-picker-list" id={listId} role="listbox" aria-label={label}>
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
    </div>}
    {listError && <p className="settings-error" role="alert">{t("settings.look23.listError")}</p>}
    {saveError && <div className="settings-error" role="alert"><ErrorMessage error={saveError} /></div>}
    {hint && <p id={`${listId}-hint`} className="settings-description">{hint}</p>}
    <div className="font-picker-preview" role="region" aria-label={t("settings.look23.preview")}
      style={{ fontFamily: stack, ...(kind === "terminal" ? { fontSize: `${size}px`, lineHeight: `${rowHeightPx(measured, lineHeight)}px` } : {}) }}>
      <div>{t("settings.look23.sampleMarks")}</div><div>{t("settings.look23.sampleCode")}</div>
    </div>
  </div>;
}