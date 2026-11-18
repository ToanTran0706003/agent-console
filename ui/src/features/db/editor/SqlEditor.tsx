import { useLayoutEffect, useRef, type MutableRefObject } from "react";
import { autocompletion, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, toggleComment } from "@codemirror/commands";
import { PostgreSQL, sql, type SQLNamespace } from "@codemirror/lang-sql";
import { bracketMatching, defaultHighlightStyle, HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, keymap, lineNumbers, type DecorationSet } from "@codemirror/view";
import { t } from "../../../i18n";
import { useUi } from "../../../state/ui";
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
};

const setError = StateEffect.define<Range | null>();
const sqlHighlight = HighlightStyle.define(defaultHighlightStyle.specs.map(spec =>
  typeof spec.color === "string" ? { ...spec, color: `color-mix(in srgb, ${spec.color} 42%, var(--foreground))` } : spec));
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
    (schema[table.schema] ??= Object.create(null))[table.name] = table.columns ?? [];
  }
  for (const fn of completions?.functions ?? []) {
    (schema[fn.schema] ??= Object.create(null))[fn.name] ??= {
      self: { label: fn.name, type: "function", apply: /^[a-z_][a-z0-9_$]*$/.test(fn.name) ? fn.name : `"${fn.name.replaceAll('"', '""')}"` },
      children: [],
    };
  }
  return sql({ dialect: PostgreSQL, schema, defaultSchema: Object.hasOwn(schema, "public") ? "public" : undefined });
}

export function SqlEditor(props: Props) {
  const locale = useUi(state => state.language);
  const container = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const latest = useRef(props);
  const external = useRef(false);
  const compartments = useRef({ language: new Compartment(), attributes: new Compartment(), phrases: new Compartment() });
  useLayoutEffect(() => { latest.current = props; });

  useLayoutEffect(() => {
    const publishSelection = (state: EditorState) => {
      const { from, to, head } = state.selection.main;
      if (latest.current.selectionRef) latest.current.selectionRef.current = { from, to, cursor: head };
    };
    const run = (mode: "statement" | "all" | "explain") => () => {
      latest.current.onRun(mode);
      return true;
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
          keymap.of([
            { key: "Ctrl-Enter", run: run("statement") },
            { key: "Ctrl-Shift-Enter", run: run("all") },
            { key: "Ctrl-Shift-e", run: run("explain") },
            { key: "Ctrl-.", run: () => { latest.current.onCancel(); return true; } },
            { key: "Ctrl-/", run: toggleComment },
            ...searchKeymap, ...completionKeymap, ...historyKeymap, ...defaultKeymap,
          ]),
          EditorView.updateListener.of(update => {
            publishSelection(update.state);
            if (update.docChanged && !external.current) latest.current.onChange(update.state.doc.toString());
          }),
        ],
      }),
    });
    view.current = editor;
    publishSelection(editor.state);
    editor.focus();
    return () => {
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
