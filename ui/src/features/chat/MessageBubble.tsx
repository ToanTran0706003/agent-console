import type { ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { t, useT } from "../../i18n";
import { errorText } from "../../ipc/errorText";
import { Icon } from "../../ui/Icon";
import { flash } from "../../ui/flash";

/** The last folder or file name of a path, whichever slash it uses. */
export const baseName = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

type HastNode = { value?: string; children?: HastNode[] };
const textOf = (node: HastNode | undefined): string => (node ? (node.value ?? "") + (node.children ?? []).map(textOf).join("") : "");

/** Puts `text` on the clipboard and says so with `done`. */
function copy(text: string, done: string) {
  navigator.clipboard.writeText(text).then(
    () => flash(done),
    e => flash(errorText(e)),
  );
}

/** A fenced code block with its Copy button. The text copied is the code as written, without the line end markdown adds. */
function CodeBlock(props: { code: string; children: ReactNode }) {
  const t = useT();
  return (
    <div className="code">
      <button type="button" className="code-copy" onClick={() => copy(props.code, t("chat.copied"))}>
        {t("chat.copy")}
      </button>
      <pre>{props.children}</pre>
    </div>
  );
}

/**
 * What the agent writes is markdown, shown without any raw HTML. Two things in it must not reach the webview: a link
 * would navigate the whole app window away (there is no opener plugin to hand it to the browser), so a click copies the
 * address instead; an image would load from the network, so only its description is shown.
 */
export const components: Components = {
  pre: ({ node, children }) => <CodeBlock code={textOf(node as HastNode).replace(/\n$/, "")}>{children}</CodeBlock>,
  a: ({ href, children }) => (
    <a
      href={href}
      title={href}
      onClick={e => {
        e.preventDefault();
        if (href) copy(href, t("session.copied", { text: href }));
      }}
    >
      {children}
    </a>
  ),
  img: ({ alt }) => <span className="md-img">{alt}</span>,
};

/**
 * One chat bubble. `mine` is the user's (right, blue, plain text with the files they attached), `other` the agent's (left,
 * markdown). `first` and `last` tell where it sits in a run of bubbles from the same side: only the outer corners of a
 * run stay fully round. A `busy` bubble is the draft the agent is still writing.
 */
export function MessageBubble(props: { side: "mine" | "other"; text: string; attachments?: string[]; first: boolean; last: boolean; busy?: boolean }) {
  const { side, text, attachments = [], first, last, busy } = props;
  return (
    <div className={`tr-row ${side}${first ? " first" : ""}`}>
      <div className="stack">
        {text !== "" || attachments.length === 0 ? (
          <div className={`bub${first ? " f" : ""}${last ? " l" : ""}`} aria-busy={busy ? "true" : undefined}>
            {side === "mine" ? (
              text
            ) : (
              <div className="md">
                <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
                  {text}
                </ReactMarkdown>
              </div>
            )}
          </div>
        ) : null}
        {attachments.length > 0 ? (
          <div className="tr-atts">
            {attachments.map(path => (
              <span key={path} className="fchip" title={path}>
                <Icon name="file" size={14} />
                {baseName(path)}
              </span>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}
