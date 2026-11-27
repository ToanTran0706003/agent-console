import type { Api } from "./api";

export const DEADLINE_MS = {
  sessionOpen: 10_000, sessionTranscriptPage: 10_000, sessionPermission: 10_000,
  sessionAnswerQuestion: 10_000,
  // S-RS-4: a terminal open the core never answers no longer holds the view back
  ptyOpen: 10_000,
  // Ruling 8: reconnect can wait 60 seconds for an old terminal tracker.
  sessionReconnect: 60_000,
} as const satisfies Partial<Record<keyof Api, number>>;

export class DeadlineError extends Error {
  constructor(readonly method: string, readonly ms: number) {
    super(`[timeout] ${method} did not answer within ${ms / 1000} s`);
    this.name = "DeadlineError";
  }
}

export function withDeadline<T>(answer: Promise<T>, ms: number, method: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new DeadlineError(method, ms)), ms);
  });
  return Promise.race([answer, timeout]).finally(() => clearTimeout(timer));
}

export function withDeadlines<T extends Api>(api: T, table: Partial<Record<keyof Api, number>> = DEADLINE_MS): T {
  const methods = new Map<PropertyKey, unknown>();
  return new Proxy(api, {
    get(target, key) {
      const value = Reflect.get(target, key, target);
      if (typeof value !== "function") return value;
      if (!methods.has(key)) {
        const ms = table[key as keyof Api];
        methods.set(key, typeof ms === "number"
          ? (...args: unknown[]) => withDeadline(Reflect.apply(Reflect.get(target, key, target) as (...args: unknown[]) => Promise<unknown>, target, args), ms, String(key))
          : value.bind(target));
      }
      return methods.get(key);
    },
  });
}
