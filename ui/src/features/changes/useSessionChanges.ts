import { useEffect } from "react";
import { useApi } from "../../ipc/context";
import { EMPTY_ENTRY, useChanges, watchChanges, type ChangesEntry } from "../../state/changes";

/** A session's changes, kept fresh for as long as the calling view is on screen (S-CG-4). Views of one session share the work. */
export function useSessionChanges(sessionId: string): ChangesEntry {
  const api = useApi();
  useEffect(() => watchChanges(api, sessionId), [api, sessionId]);
  return useChanges(s => s.bySession[sessionId]) ?? EMPTY_ENTRY;
}
