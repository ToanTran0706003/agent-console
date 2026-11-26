import { en, vi } from "../index";
type Fragment = { default: Record<string, string> };
const english = import.meta.glob<Fragment>("./*.en.ts", { eager: true });
const vietnamese = import.meta.glob<Fragment>("./*.vi.ts", { eager: true });
for (const [dictionary, modules] of [[en, english], [vi, vietnamese]] as const) {
  for (const path of Object.keys(modules).sort()) Object.assign(dictionary, modules[path]!.default);
}
