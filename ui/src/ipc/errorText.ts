/** The text of a rejected `Api` call, including structured errors from the database client. */
export function errorText(e: unknown): string {
  if (typeof e === "string" || e instanceof Error) {
    return (typeof e === "string" ? e : e.message).replace(/^\[[a-z][a-z0-9_]*\] /, "");
  }
  if (typeof e === "object" && e !== null && "message" in e && typeof e.message === "string") {
    return e.message;
  }
  return String(e);
}
