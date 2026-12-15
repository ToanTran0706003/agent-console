import { conflictingActions, effectiveBindings, shortcutActions } from "../features/settings/panes/shortcuts/actions";
import type { IconName } from "../ui/Icon";

export type Action = {
  id: string;
  label: string;
  icon?: IconName;
  detail?: string;
  reason?: string;
  slot?: number;
  run: () => void;
};

const definitions = new Map(shortcutActions.map(row => [row.id, row]));

export function defaultCombo(id: string, slot = 0) {
  return id === "rename" ? "F2" : definitions.get(id)?.defaults[slot] ?? "";
}

export function binding(id: string, bindings: Record<string, string[] | undefined>, slot?: number) {
  const action = definitions.get(id);
  const saved = action ? effectiveBindings(action, bindings) : id === "rename" ? [defaultCombo(id)] : [];
  const keys = slot === undefined ? saved : saved.slice(slot, slot + 1);
  return { keys, conflict: !!action && keys.length > 0 && conflictingActions(action, keys, bindings).length > 0 };
}

const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();

export function rank(query: string, label: string, detail = "") {
  const name = plain(label);
  const more = plain(detail);
  let score = 0;
  for (const word of plain(query).trim().split(/\s+/)) {
    const index = name.indexOf(word);
    if (index < 0 && !more.includes(word)) return Infinity;
    score = Math.max(score, index < 0 ? 3 : !index ? 0 : /[^a-z0-9]/.test(name[index - 1]!) ? 1 : 2);
  }
  return score;
}
