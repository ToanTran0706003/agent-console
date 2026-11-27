import { memo, useMemo, useState, type ReactNode } from "react";
import ReactMarkdown, { defaultUrlTransform, type Components, type UrlTransform } from "react-markdown";
import remarkGfm from "remark-gfm";
import { t, useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { copy } from "../../ui/copy";
import { Tooltip } from "../../ui/Tooltip";
import { MarkdownPicture, SentAttachment } from "./images/ChatPictures";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { splitMarkdownBlocks } from "./markdownBlocks";

const MarkdownBlock = memo(function MarkdownBlock({ text, shown }: { text: string; shown: Components }) {
  return <ReactMarkdown remarkPlugins={[remarkGfm]} components={shown} urlTransform={keepImageSource}>{text}</ReactMarkdown>;
});

/** The last folder or file name of a path, whichever slash it uses. */
export const baseName = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

type HastNode = { value?: string; children?: HastNode[] };
const textOf = (node: HastNode | undefined): string => (node ? (node.value ?? "") + (node.children ?? []).map(textOf).join("") : "");

/** A fenced code block with its Copy button. The text copied is the code as written, without the line end markdown adds. */
function CodeBlock(props: { code: string; language: string; children: ReactNode; sessionId?: string }) {
  const t = useT();
  const api = useApi(); const [opening, setOpening] = useState(false);
  async function openSql() {
    if (opening) return;
    setOpening(true);
    try {
      const { openSqlFromReply } = await import("../db/ask/AskAgentMenu");
      await openSqlFromReply(api, props.sessionId, props.code);
    } catch (error) { flash(describeError(error)); }
    finally { setOpening(false); }
  }
  return (
    <div className="code">
      <div className="code-head"><span>{props.language || t("p4.code")}</span>
      {props.language.toLowerCase() === "sql" && <button type="button" className="btn btn-ghost btn-xs" style={{ marginLeft: "auto" }} disabled={opening} aria-busy={opening}
        onClick={() => void openSql()}>{t("db.ask.openSql")}</button>}
      <button type="button" className="btn btn-ghost btn-xs code-copy" onClick={() => copy(props.code, t("chat.copied"))}>
        {t("chat.copy")}
      </button>
      </div>
      <pre>{props.children}</pre>
    </div>
  );
}

const codeBlock = (node: HastNode | undefined, children: ReactNode, sessionId?: string) => <CodeBlock sessionId={sessionId}
  language={String((node?.children?.[0] as { properties?: { className?: string[] } })?.properties?.className?.find(c => c.startsWith("language-"))?.slice(9) ?? "")}
  code={textOf(node).replace(/\n$/, "")}>{children}</CodeBlock>;

/**
 * What the agent writes is markdown, shown without any raw HTML. Two things in it must not reach the webview: a link
 * would navigate the whole app window away (there is no opener plugin to hand it to the browser), so a click copies the
 * address instead; an image would load from the network, so only its description is shown.
 */
export const components: Components = {
  pre: ({ node, children }) => codeBlock(node as HastNode, children),
  a: ({ href, children }) => (
    <Tooltip content={href ?? ""}><a
      href={href}
      onClick={e => {
        e.preventDefault();
        if (href) copy(href, t("session.copied", { text: href }));
      }}
    >
      {children}
    </a></Tooltip>
  ),
  img: ({ alt }) => <span className="md-img">{alt}</span>,
};

/** A link keeps the safe default; an image keeps its address as written, since only the core reads it (S-IMG-2). */
const keepImageSource: UrlTransform = (url, key) => key === "src" ? url : defaultUrlTransform(url);

/** The transcript's components: a Markdown image with a local path is drawn through the core (S-IMG-2, S-IMG-3). */
function sessionComponents(sessionId: string): Components {
  return { ...components, pre: ({ node, children }) => codeBlock(node as HastNode, children, sessionId),
    img: ({ src, alt }) => <MarkdownPicture sessionId={sessionId} src={typeof src === "string" ? src : ""} alt={alt ?? ""} /> };
}

/**
 * One message. `mine` is the user's right-aligned neutral bubble with attachments; `other` is unboxed markdown.
 * `first` and `last` preserve run grouping; every user bubble has the same corners. `busy` is the streaming draft.
 */
export function MessageBubble(props: { side: "mine" | "other"; text: string; attachments?: string[]; first: boolean; last: boolean; busy?: boolean; sessionId?: string }) {
  const { side, text, attachments = [], first, last, busy, sessionId } = props;
  const shown = useMemo(() => sessionId ? sessionComponents(sessionId) : components, [sessionId]);
  const blocks = useMemo(() => busy ? splitMarkdownBlocks(text) : null, [busy, text]);
  return (
    <div className={`tr-row ${side}${first ? " first" : ""}`}>
      <div className="stack">
        {text !== "" || attachments.length === 0 ? (
          <div className={`bub${first ? " f" : ""}${last ? " l" : ""}`} aria-busy={busy ? "true" : undefined}>
            {side === "mine" ? (
              text
            ) : (
              <div className="md">
                {blocks ? [...blocks.done, blocks.tail].map((block, index) => <MarkdownBlock key={index} text={block} shown={shown} />) : <ReactMarkdown remarkPlugins={[remarkGfm]} components={shown} urlTransform={keepImageSource}>
                  {text}
                </ReactMarkdown>}
              </div>
            )}
          </div>
        ) : null}
        {attachments.length > 0 ? (
          <div className="tr-atts">
            {attachments.map(path => sessionId ? <SentAttachment key={path} sessionId={sessionId} path={path} /> : (
              <Tooltip key={path} content={path}><span className="fchip" aria-label={path}>
                <Icon name="file" size={14} />
                {baseName(path)}
              </span></Tooltip>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}
