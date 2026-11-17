import type { Language } from "../bindings/Language";
import { useUi } from "../state/ui";
import { en } from "./en";
import { vi } from "./vi";
import { APP_NAME } from "../app/constants";

export type Key = keyof typeof en;

/** Translate `key` into the current language; `{name}` in the text is replaced from `vars`. Falls back to English, then to the key. */
export function t(key: Key, vars?: Record<string, string | number>): string {
  const dictionary: Partial<Record<Key, string>> = useUi.getState().language === "vi" ? vi : en;
  const text = dictionary[key] ?? en[key] ?? key;
  const values: Record<string, string | number> = { app: APP_NAME, ...vars };
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => (name in values ? String(values[name]) : whole));
}

/**
 * Switch the display language without saving it (tests call this in `beforeEach`). To change and
 * save the user's choice use `useUi.getState().setLanguage`.
 */
export function setLanguage(lang: Language): void {
  useUi.setState({ language: lang });
}

/** `t` for a component: re-renders it when the language changes. */
export function useT(): typeof t {
  useUi(s => s.language);
  return t;
}
