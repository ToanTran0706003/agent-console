import { render, type RenderResult } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement, ReactNode } from "react";
import { ApiProvider, setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { resetters } from "../state/registry";

/**
 * Render `ui` on a fresh `FakeApi` (or the one given) with every store reset. Does not touch the
 * language: it is Vietnamese unless the test calls `setLanguage("en")` in `beforeEach`.
 */
export function renderWithApi(
  ui: ReactElement,
  api = new FakeApi(),
): RenderResult & { api: FakeApi; user: ReturnType<typeof userEvent.setup> } {
  for (const reset of resetters) reset();
  setCurrentApi(api);
  // `wrapper` (not an inline provider) so `rerender` keeps the api too.
  const wrapper = ({ children }: { children: ReactNode }) => <ApiProvider api={api}>{children}</ApiProvider>;
  const result = render(ui, { wrapper });
  return { ...result, api, user: userEvent.setup() };
}
