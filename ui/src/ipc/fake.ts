import type { AppInfo } from "../bindings/AppInfo";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { Api, EventName, EventPayload } from "./api";
import { defaultSeed, type Seed } from "./seed";

/**
 * In-memory `Api`: the browser dev server (`npm --prefix ui run dev`) and every UI test run on it.
 * Each command is appended to `calls`; subscriptions (`on`) and the `emit` helper are not commands, so
 * `calls.at(-1)` always names the last thing a component asked for.
 */
export class FakeApi implements Api {
  readonly seed: Seed;
  calls: { name: string; args: unknown[] }[] = [];
  /** What `pickFolder` resolves with. Stays set until a test changes it. */
  nextFolder: string | null = null;
  private listeners = new Map<EventName, Set<(payload: never) => void>>();

  constructor(seed: Seed = defaultSeed()) {
    this.seed = seed;
  }

  async appInfo(): Promise<AppInfo> {
    this.log("appInfo");
    return structuredClone(this.seed.appInfo);
  }

  async settingsGet(): Promise<Settings> {
    this.log("settingsGet");
    return structuredClone(this.seed.settings);
  }

  /** Same contract as the Rust side: an absent key keeps the value, `null` clears a path. */
  async settingsSet(patch: SettingsPatch): Promise<Settings> {
    this.log("settingsSet", patch);
    const settings: Record<string, unknown> = this.seed.settings;
    for (const [key, value] of Object.entries(patch)) {
      if (value !== undefined) settings[key] = value;
    }
    this.emit("settings-changed", structuredClone(this.seed.settings));
    return structuredClone(this.seed.settings);
  }

  async pickFolder(): Promise<string | null> {
    this.log("pickFolder");
    return this.nextFolder;
  }

  async windowMinimize(): Promise<void> {
    this.log("windowMinimize");
  }

  async windowToggleMaximize(): Promise<void> {
    this.log("windowToggleMaximize");
  }

  async windowClose(): Promise<void> {
    this.log("windowClose");
  }

  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void {
    const handlers = this.listeners.get(event) ?? new Set();
    this.listeners.set(event, handlers);
    handlers.add(handler);
    return () => {
      handlers.delete(handler);
    };
  }

  /** Test and dev helper: deliver a core event to every subscriber, as the Tauri bridge would. */
  emit<E extends EventName>(event: E, payload: EventPayload[E]): void {
    for (const handler of [...(this.listeners.get(event) ?? [])]) handler(payload as never);
  }

  private log(name: string, ...args: unknown[]): void {
    this.calls.push({ name, args });
  }
}
