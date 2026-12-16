import type { ReactNode } from "react";

export function SearchableSetting({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return <div data-settings-row data-settings-section={id} data-settings-search-title={title}>{children}</div>;
}
