import type { Language } from "../bindings/Language";
import { useUi } from "../state/ui";
import { en as baseEn } from "./en";
import { vi as baseVi } from "./vi";
import { APP_NAME } from "../app/constants";

type Fragment = { default: Record<string, string> };
export const settingsEn = import.meta.glob<Fragment>("./settings/*.en.ts", { eager: true });
export const settingsVi = import.meta.glob<Fragment>("./settings/*.vi.ts", { eager: true });
const merge = (modules: Record<string, Fragment>): Record<string, string> => Object.assign({}, ...Object.keys(modules).sort().map(path => modules[path]!.default));
// Fragments are discovered at build time: a new package needs no central import or key-union edit.
export const en: Record<string, string> = { ...baseEn, ...merge(settingsEn) };
export const vi: Record<string, string> = { ...baseVi, ...merge(settingsVi) };
export type Key = keyof typeof en;

export const locales = { vi: "vi-VN", en: "en-US" } as const;
const formatters = Object.fromEntries(Object.entries(locales).map(([language, locale]) => [language, {
  number: new Intl.NumberFormat(locale), plural: new Intl.PluralRules(locale),
}])) as Record<Language, { number: Intl.NumberFormat; plural: Intl.PluralRules }>;

/** Translate `key` into the current language; `{name}` in the text is replaced from `vars`. Falls back to English, then to the key. */
export function t(key: Key, vars?: Record<string, string | number>): string {
  const language = useUi.getState().language;
  const dictionary: Partial<Record<Key, string>> = language === "vi" ? vi : en;
  const formatter = formatters[language];
  const count = typeof vars?.n === "number" ? vars.n : vars?.count;
  const plural = typeof count === "number" ? dictionary[`${key}.${formatter.plural.select(count)}`] : undefined;
  const text = plural ?? dictionary[key] ?? en[key] ?? key;
  const values: Record<string, string | number> = { app: APP_NAME, ...vars };
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    return name in values ? typeof value === "number" ? formatter.number.format(value) : String(value) : whole;
  });
}

const pad = (n: number) => String(n).padStart(2, "0");

/** `dd/MM/yyyy HH:mm` in local time, shared by both interface languages. */
export function formatDateTime(iso: string): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return iso;
  return `${pad(at.getDate())}/${pad(at.getMonth() + 1)}/${at.getFullYear()} ${pad(at.getHours())}:${pad(at.getMinutes())}`;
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
