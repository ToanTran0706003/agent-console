import { useLayoutEffect, useRef, useState } from "react";
import type { Session } from "../bindings/Session";
import { ErrorBoundary } from "../app/ErrorBoundary";
import { useT } from "../i18n";
import { composing } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { ChatView } from "./ChatView";
import "./Chat.css";

export function Chat({ session, active, finding, closeFind }: {
  session: Session; active: boolean; finding: boolean; closeFind: () => void;
}) {
  return <ErrorBoundary fallback="inline">
    {active && finding && <Find close={closeFind} />}
    <ChatView sessionId={session.id} active={active} />
  </ErrorBoundary>;
}

function Find({ close }: { close: () => void }) {
  const t = useT();
  const field = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [index, select] = useState(0);
  const [count, setCount] = useState(0);
  useLayoutEffect(() => {
    const list = field.current?.closest(".pane-body")?.querySelector(".tr-list");
    if (!list) return;
    const update = () => {
      const matches: Range[] = [];
      if (query) {
        const walker = document.createTreeWalker(list, NodeFilter.SHOW_TEXT);
        const pattern = new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "giu");
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
          if (node.parentElement?.closest("[hidden], [aria-hidden=true]")) continue;
          for (const found of (node.textContent ?? "").matchAll(pattern)) {
            const range = document.createRange();
            range.setStart(node, found.index);
            range.setEnd(node, found.index + found[0].length);
            matches.push(range);
          }
        }
      }
      setCount(matches.length);
      const at = Math.min(index, Math.max(0, matches.length - 1));
      if (at !== index) select(at);
      const match = matches[at];
      match?.startContainer.parentElement?.scrollIntoView?.({ block: "nearest" });
      if (typeof Highlight !== "undefined") {
        if (match) CSS.highlights.set("chat-result", new Highlight(match));
        else CSS.highlights.delete("chat-result");
      }
    };
    update();
    const observer = new MutationObserver(update);
    observer.observe(list, { subtree: true, childList: true, characterData: true });
    return () => {
      observer.disconnect();
      if (typeof Highlight !== "undefined") CSS.highlights.delete("chat-result");
    };
  }, [query, index]);
  const step = (dir: number) => { if (count) select((index + dir + count) % count); };
  function dismiss() {
    field.current?.closest(".pane-body")?.querySelector<HTMLTextAreaElement>(".compose textarea")?.focus();
    close();
  }
  return <div className="chat-find" data-local-escape onKeyDown={e => {
    if (composing(e)) return;
    if (e.key === "Escape") dismiss();
    else if (e.key === "Enter" && e.target === field.current) step(e.shiftKey ? -1 : 1);
  }}>
    <input ref={field} type="search" autoFocus value={query} aria-label={t("next.chat.find")} placeholder={t("next.chat.find")}
      onChange={e => { setQuery(e.target.value); select(0); }} />
    <small role="status">{query && (count ? t("terminal.findCount", { i: index + 1, n: count }) : t("terminal.findNone"))}</small>
    <button disabled={!count} title={t("terminal.findPrevious")} onClick={() => step(-1)}><Icon name="chevl" /></button>
    <button disabled={!count} title={t("terminal.findNext")} onClick={() => step(1)}><Icon name="chevr" /></button>
    <button title={t("terminal.findClose")} onClick={dismiss}><Icon name="x" /></button>
  </div>;
}
