import { useRef } from "react";
import { useT } from "../../../i18n";
import { useSessions } from "../../../state/sessions";
import { Icon } from "../../../ui/Icon";
import { Tooltip } from "../../../ui/Tooltip";
import { baseName } from "../MessageBubble";
import { ImageTile } from "./ImageTile";
import { useChatImage } from "./useChatImage";
import { useVisible } from "./useVisible";
import { useImageViewer } from "./viewer";

/** Names a picture usually has; only these hold an 80 px box while the core answers, so a text file never jumps. */
const LOOKS_LIKE = /\.(png|jpe?g|gif|webp)$/i;

/** A sent attachment (S-IMG-2): an 80 px tile when the core shows it, else the file chip; a gone picture says so. */
export function SentAttachment({ sessionId, path }: { sessionId: string; path: string }) {
  const t = useT();
  const ref = useRef<HTMLSpanElement>(null);
  const { state } = useChatImage(sessionId, path, useVisible(ref));
  if (state === "ready") return <ImageTile sessionId={sessionId} path={path} size={80} onOpen={() => useImageViewer.getState().show(sessionId, path)} />;
  if (state === "loading" && LOOKS_LIKE.test(path)) return <span ref={ref} className="img-tile img-wait" style={{ width: 80, height: 80 }} aria-hidden="true" />;
  return (
    <Tooltip content={path}><span ref={ref} className="fchip" aria-label={path}>
      <Icon name="file" size={14} />
      {baseName(path)}
      {state === "missing" ? <span className="fchip-note">· {t("img.gone")}</span> : null}
    </span></Tooltip>
  );
}

/** A picture an agent read with its Read tool (S-IMG-2): one tile when the core shows it, nothing otherwise. */
export function ReadPicture({ sessionId, path }: { sessionId: string; path: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const { state } = useChatImage(sessionId, path, useVisible(ref));
  if (state === "ready") return <ImageTile sessionId={sessionId} path={path} size={80} onOpen={() => useImageViewer.getState().show(sessionId, path)} />;
  return state === "loading" ? <span ref={ref} className="img-probe" aria-hidden="true" /> : null;
}

/** `src` of a Markdown image as the core can read it, or null for any address with a scheme (http, data, file…) and
 * for a network path (`\\host\share`) outside the session folder (S-IMG-3). */
export function localSource(src: string, cwd: string | undefined): string | null {
  let path = src;
  try {
    path = decodeURIComponent(src);
  } catch {
    // keep it as written
  }
  if (/^[a-z]:[\\/]/i.test(path)) return path;
  if (path.startsWith("\\\\")) {
    // Touching \\host\share can send the user's Windows sign-in to that host; only a network session folder (WSL) holds one.
    const root = cwd?.replace(/[\\/]+$/, "").toLowerCase();
    return root && path.toLowerCase().startsWith(`${root}\\`) ? path : null;
  }
  if (/^[a-z][a-z0-9+.-]*:/i.test(path) || path.startsWith("//") || !cwd) return null;
  const rel = path.replace(/^\.[\\/]/, "").replace(/\//g, "\\");
  return `${cwd.replace(/[\\/]+$/, "")}\\${rel}`;
}

/** A Markdown image whose address is a local path (S-IMG-2): shown at most 384 px high; else its description. */
export function MarkdownPicture({ sessionId, src, alt }: { sessionId: string; src: string; alt: string }) {
  const cwd = useSessions(s => s.byId[sessionId]?.cwd);
  const path = localSource(src, cwd);
  const ref = useRef<HTMLSpanElement>(null);
  const { url, state } = useChatImage(sessionId, path ?? "", useVisible(ref) && path !== null);
  if (path === null || state === "missing" || state === "refused") return <span className="md-img">{alt}</span>;
  return (
    <span ref={ref} className="md-pic">
      {url ? (
        <button type="button" className="md-pic-open" aria-label={alt || baseName(path)} onClick={() => useImageViewer.getState().show(sessionId, path)}>
          <img src={url} alt={alt} />
        </button>
      ) : <span className="md-pic-wait" aria-hidden="true" />}
    </span>
  );
}
