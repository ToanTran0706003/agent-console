import { useEffect, useState } from "react";
import { needsYou, stateKey } from "../features/sidebar/status";
import { t, useT } from "../i18n";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";

/**
 * What a screen reader hears about the sessions (S-GL-8, UI_AUDIT_3 finding 1): a session that starts to need you (a
 * permission, a finished turn you have not seen, a failure), and every state change of the open session. One polite region,
 * on the page before anything is said in it; loading the sessions says nothing.
 */
export function Announcer() {
  const translate = useT();
  const [selectedCount, setSelectedCount] = useState<number | null>(null);
  useEffect(() => {
    return useUi.subscribe((now, before) => {
      if (now.selectedSessions.size !== before.selectedSessions.size) setSelectedCount(now.selectedSessions.size);
    });
  }, []);
  const [text, setText] = useState("");
  useEffect(
    () =>
      useSessions.subscribe((now, before) => {
        if (!before.loaded) return;
        const { view, currentSessionId } = useUi.getState();
        const open = view === "chat" ? currentSessionId : null;
        for (const s of Object.values(now.byId)) {
          const was = before.byId[s.id];
          if (!was || was === s) continue;
          if ((s.id === open && s.state !== was.state) || (needsYou(s) && !needsYou(was))) {
            setText(t("announce.session", { title: s.title, state: t(stateKey(s.state)) }));
          }
        }
      }),
    [],
  );
  return (
    <>
      <div className="sr-only" aria-live="polite" data-announcer>{text}</div>
      <div className="sr-only" aria-live="polite" aria-atomic="true" data-selection-announcer>
        {selectedCount === null ? "" : translate("sidebar.selection.count", { n: selectedCount })}
      </div>
    </>
  );
}
