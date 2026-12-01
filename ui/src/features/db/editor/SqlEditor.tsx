import { useImperativeHandle, useLayoutEffect, useRef, type MutableRefObject, type Ref } from "react";
import { autocompletion, closeCompletion, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, toggleComment } from "@codemirror/commands";
import { PostgreSQL, sql, type SQLNamespace } from "@codemirror/lang-sql";
import { bracketMatching, defaultHighlightStyle, HighlightStyle, syntaxHighlighting, type TagStyle } from "@codemirror/language";
import { search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, Prec, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, keymap, lineNumbers, type DecorationSet } from "@codemirror/view";
import { t } from "../../../i18n";
import { useUi } from "../../../state/ui";
import { composing } from "../../../ui/hotkeys";
import type { QueryCatalog } from "../catalog";

type Range = { from: number; to: number };
type Props = {
  value: string;
  onChange(v: string): void;
  onRun(mode: "statement" | "all" | "explain"): void;
  onCancel(): void;
  completions?: QueryCatalog;
  errorRange?: Range | null;
  label: string;
  selectionRef?: MutableRefObject<(Range & { cursor: number }) | null>;
  focusRef?: Ref<{ focus(): void }>;
};

const setError = StateEffect.define<Range | null>();

/** What a key asks of the query: Ctrl+Enter runs the statement, Ctrl+Shift+Enter all, Ctrl+Shift+E explains, Ctrl+. cancels. */
function queryShortcut(event: KeyboardEvent): "statement" | "all" | "explain" | "cancel" | null {
  if (composing(event) || !event.ctrlKey || event.altKey || event.metaKey) return null;
  if (event.key === "Enter") return event.shiftKey ? "all" : "statement";
  if (event.shiftKey && event.key.toLowerCase() === "e") return "explain";
  return !event.shiftKey && event.key === "." ? "cancel" : null;
}

// On Windows Ctrl+Enter belongs to the query shortcuts, including when they yield to IME.
const editorKeymap = defaultKeymap.map(binding =>
  binding.key === "Mod-Enter" ? { ...binding, key: undefined, mac: "Cmd-Enter" } : binding);
/**
 * The editor draws code in greys only (S-VI-1, S-VI-13): keywords in `--foreground` at weight 600, strings and numbers in
 * `--muted-foreground`, comments in `--meta-foreground`, everything else in `--foreground`. The styles are CodeMirror's own, so the
 * tags are found by their default colour: `tags` live in `@lezer/highlight`, which ARCHITECTURE §1 does not list. `found` names the
 * roles that were seen; the test fails when one is missing, so a change of CodeMirror's palette cannot silently drop a style.
 */
const DEFAULT_COLOUR_ROLE = { "#708": "keyword", "#a11": "string", "#164": "number", "#940": "comment" } as const;
type Role = (typeof DEFAULT_COLOUR_ROLE)[keyof typeof DEFAULT_COLOUR_ROLE];
export function greySqlStyle(specs: readonly TagStyle[]): { specs: TagStyle[]; found: Set<Role> } {
  const found = new Set<Role>();
  const greyed = specs.map((spec): TagStyle => {
    if (typeof spec.color !== "string") return spec;
    const role = (DEFAULT_COLOUR_ROLE as Record<string, Role | undefined>)[spec.color];
    if (role) found.add(role);
    const color = role === "string" || role === "number" ? "var(--muted-foreground)" : role === "comment" ? "var(--meta-foreground)" : "var(--foreground)";
    return role === "keyword" ? { ...spec, color, fontWeight: "600" } : { ...spec, color };
  });
  return { specs: greyed, found };
}
const sqlHighlight = HighlightStyle.define(greySqlStyle(defaultHighlightStyle.specs).specs);
const errorMark = Decoration.mark({ class: "db-sql-error" });
const errors = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    if (transaction.docChanged) marks = Decoration.none;
    for (const effect of transaction.effects) {
      if (!effect.is(setError)) continue;
      const range = effect.value;
      const length = transaction.newDoc.length;
      const from = range ? Math.min(Math.max(0, range.from), Math.max(0, length - 1)) : 0;
      const to = range ? Math.min(Math.max(from + 1, range.to), length) : 0;
      marks = to > from ? Decoration.set([errorMark.range(from, to)]) : Decoration.none;
    }
    return marks;
  },
  provide: field => EditorView.decorations.from(field),
});

function language(completions: Props["completions"]) {
  const schema: Record<string, Record<string, SQLNamespace>> = Object.create(null);
  for (const name of completions?.schemas ?? []) schema[name] = Object.create(null);
  for (const table of completions?.tables ?? []) {
    (schema[table.schema] ??= Object.create(null))[table.name] = (table.columns ?? []).map(column => typeof column === "string" ? column : ({
      label: column.name, type: "property", detail: column.type_name,
      apply: /^[a-z_][a-z0-9_$]*$/.test(column.name) ? column.name : `"${column.name.replaceAll('"', '""')}"`,
    }));
  }
  for (const fn of completions?.functions ?? []) {
    (schema[fn.schema] ??= Object.create(null))[fn.name] ??= {
      self: { label: fn.name, type: "function", apply: /^[a-z_][a-z0-9_$]*$/.test(fn.name) ? fn.name : `"${fn.name.replaceAll('"', '""')}"` },
      children: [],
    };
  }
  return sql({ dialect: PostgreSQL, schema, defaultSchema: completions?.defaultSchema ?? (Object.hasOwn(schema, "public") ? "public" : undefined) });
}

export function SqlEditor(props: Props) {
  const locale = useUi(state => state.language);
  const container = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const latest = useRef(props);
  const external = useRef(false);
  const compartments = useRef({ language: new Compartment(), attributes: new Compartment(), phrases: new Compartment() });
  useLayoutEffect(() => { latest.current = props; });
  useImperativeHandle(props.focusRef, () => ({ focus: () => view.current?.focus() }), []);

  useLayoutEffect(() => {
    const publishSelection = (state: EditorState) => {
      const { from, to, head } = state.selection.main;
      if (latest.current.selectionRef) latest.current.selectionRef.current = { from, to, cursor: head };
    };
    const config = compartments.current;
    const editor = new EditorView({
      parent: container.current!,
      state: EditorState.create({
        doc: latest.current.value,
        extensions: [
          lineNumbers(), history(), bracketMatching(), syntaxHighlighting(sqlHighlight),
          search(), autocompletion(), errors,
          config.language.of([]), config.attributes.of([]), config.phrases.of([]),
          Prec.high(EditorView.domEventHandlers({
            keydown(event) {
              const shortcut = queryShortcut(event);
              if (!shortcut) return false;
              if (shortcut === "cancel") latest.current.onCancel();
              else latest.current.onRun(shortcut);
              return true;
            },
          })),
          keymap.of([
            { key: "Ctrl-/", run: toggleComment },
            ...searchKeymap, ...completionKeymap, ...historyKeymap, ...editorKeymap,
          ]),
          EditorView.updateListener.of(update => {
            publishSelection(update.state);
            if (update.docChanged && !external.current) latest.current.onChange(update.state.doc.toString());
          }),
        ],
      }),
    });
    // A query shortcut ends the word being typed, so its completion popup closes with it. A capture listener, not a CodeMirror
    // handler or observer: while a query runs, the global Ctrl+. hotkey prevents the key first and CodeMirror then ignores it.
    const closePopup = (event: KeyboardEvent) => { if (queryShortcut(event)) closeCompletion(editor); };
    editor.dom.addEventListener("keydown", closePopup, true);
    view.current = editor;
    publishSelection(editor.state);
    editor.focus();
    return () => {
      editor.dom.removeEventListener("keydown", closePopup, true);
      editor.destroy();
      view.current = null;
      if (latest.current.selectionRef) latest.current.selectionRef.current = null;
    };
  }, []);

  const { completions, errorRange, label, value } = props;
  useLayoutEffect(() => {
    view.current?.dispatch({ effects: compartments.current.language.reconfigure(language(completions)) });
  }, [completions]);
  useLayoutEffect(() => {
    view.current?.dispatch({ effects: [
      compartments.current.attributes.reconfigure(EditorView.contentAttributes.of({ "aria-label": label, spellcheck: "false" })),
      compartments.current.phrases.reconfigure(EditorState.phrases.of({
        Find: t("db.editor.find"), Replace: t("db.editor.replace"),
        next: t("db.editor.next"), previous: t("db.editor.previous"), all: t("db.editor.all"),
        "match case": t("db.editor.case"), regexp: t("db.editor.regexp"), "by word": t("db.editor.word"),
        replace: t("db.editor.replace"), "replace all": t("db.editor.replaceAll"), close: t("db.editor.close"),
        Completions: t("db.editor.completions"), "Go to line": t("db.editor.line"), go: t("db.editor.go"),
        "current match": t("db.editor.match"), "on line": t("db.editor.onLine"),
        "replaced match on line $": t("db.editor.replacedLine"), "replaced $ matches": t("db.editor.replaced"),
      })),
    ] });
  }, [label, locale]);
  useLayoutEffect(() => {
    const editor = view.current;
    if (!editor || editor.state.doc.toString() === value) return;
    external.current = true;
    try {
      editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: value } });
    } finally {
      external.current = false;
    }
  }, [value]);
  useLayoutEffect(() => { view.current?.dispatch({ effects: setError.of(errorRange ?? null) }); }, [errorRange]);

  return <div className="db-sql-editor" ref={container} />;
}
