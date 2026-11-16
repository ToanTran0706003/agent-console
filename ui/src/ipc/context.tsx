import { createContext, useContext, type ReactNode } from "react";
import type { Api } from "./api";
import { api as defaultApi } from "./index";

const ApiContext = createContext<Api | null>(null);

let current: Api = defaultApi;

/** The api stores use for side effects (they never take one as a parameter). */
export function setCurrentApi(api: Api): void {
  current = api;
}

export function currentApi(): Api {
  return current;
}

export function ApiProvider({ api, children }: { api: Api; children: ReactNode }) {
  setCurrentApi(api);
  return <ApiContext.Provider value={api}>{children}</ApiContext.Provider>;
}

/** The api of the nearest `ApiProvider`, or the real/fake one picked by `ipc/index.ts`. */
export function useApi(): Api {
  return useContext(ApiContext) ?? defaultApi;
}
