import { useEffect, useRef, useState } from "react";
import type { Hit } from "../../bindings/Hit";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { registerPaletteSource } from "../palette/search";

/** S-SE-14: mounted only with the palette, so hidden UI never searches transcripts. */
export function useSessionSearchSource(query: string): DescribedError | "" {
  const api = useApi();
  const enabled = useSettings(s => s.settings?.usage.session_search ?? false);
  const q = query.trim();
  const [result, setResult] = useState<{ query: string; hits: Hit[]; error: DescribedError | "" }>();
  const current = useRef({ enabled, query: q, result });
  current.current = { enabled, query: q, result };
  useEffect(() => registerPaletteSource((query, _data, t) => {
    const state = current.current;
    if (!state.enabled || !query.trim() || state.query !== query.trim() || state.result?.query !== query.trim()) return [];
    return [{ id: "session-contents", label: t("settings.s.contents"), items: state.result.hits.slice(0, 50).map(hit => ({
      id: `session-content-${hit.session_id}`, title: hit.title, sub: hit.snippet, badge: t("palette.sessions"), icon: "search",
      run: () => useUi.getState().openSession(hit.session_id),
    })) }];
  }), []);
  useEffect(() => {
    setResult(undefined);
    if (!enabled || !q) return;
    let active = true;
    const timer = setTimeout(() => {
      api.sessionSearch(q).then(hits => { if (active) setResult({ query: q, hits, error: "" }); }, e => { if (active) setResult({ query: q, hits: [], error: describeError(e) }); });
    }, 250);
    return () => { active = false; clearTimeout(timer); };
  }, [api, enabled, q]);
  return enabled && result?.query === q ? result.error : "";
}
