import type { JSX } from "react";
import type { DbConnection } from "../../bindings/DbConnection";

export function ConnectionDialog(_props: {
  connection: DbConnection | null;
  startWithUri?: boolean;
  onClose(): void;
  onSaved(c: DbConnection): void;
  onDeleted(id: string): void;
}): JSX.Element | null {
  return null;
}
