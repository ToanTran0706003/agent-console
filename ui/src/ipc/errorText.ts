/** The text of a rejected `Api` call: Tauri rejects with the command's `String` error, the fake with an `Error`. */
export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
