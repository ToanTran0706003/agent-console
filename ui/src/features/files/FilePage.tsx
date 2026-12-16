import { useEffect, useRef, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import type { FileRead } from "../../bindings/FileRead";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useUi, type Viewer } from "../../state/ui";
import { flash } from "../../ui/flash";
import { ErrorState } from "../../ui/ErrorState";
import { Icon } from "../../ui/Icon";
import { ViewerBar } from "../../ui/ViewerBar";
import { Tooltip } from "../../ui/Tooltip";
import { components } from "../chat/MessageBubble";
import { useSessionChanges } from "../changes/useSessionChanges";
import { ImageView } from "./ImageView";
import { absolutePath, formatSize, isImage, isMarkdown, isSameFile } from "./tree";
import "./files.css";

type Shown = { key: string; read: FileRead } | { key: string; error: DescribedError };

/** The text as lines: Windows line ends read as one, and the line end that ends the last line does not start another. */
function linesOf(text: string): string[] {
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  if (lines.length > 1 && lines.at(-1) === "") lines.pop();
  return lines;
}

/** Code: monospace, a number for each line. The numbers are a column of their own so that selecting and copying takes only the code. */
function CodeView(props: { text: string; label: string }) {
  const lines = linesOf(props.text);
  const numbers = lines.length === 1 && lines[0] === "" ? "" : lines.map((_, i) => i + 1).join("\n");
  return (
    <div className="fv-code" role="region" aria-label={props.label} tabIndex={0}>
      <pre className="fv-gutter" aria-hidden="true">
        {numbers}
      </pre>
      <pre className="fv-text">{lines.join("\n")}</pre>
    </div>
  );
}

/**
 * One file of the session's folder in the main area, in place of the chat or the terminal, read only (S-DT-7): code with line
 * numbers, markdown rendered as the chat renders it (no raw HTML, no image from the network, a link copies its address), a
 * picture as a picture (S-DT-9), and for a binary file, one over 1 MB or a picture over 20 MB only a message and a way to open
 * it in VS Code. The file is read again whenever the worktree's status is, so what the agent writes shows up.
 */
export function FilePage(props: { session: Session; viewer: Extract<Viewer, { kind: "file" }> }) {
  const { session, viewer } = props;
  const t = useT();
  const api = useApi();
  const language = useUi(s => s.language);
  const { status } = useSessionChanges(session.id);
  const [shown, setShown] = useState<Shown | null>(null);
  const [attempt, setAttempt] = useState(0);
  const path = viewer.path;

  // One read of a file at a time: a read asked for while one is on its way waits for it and is one more read after it, however
  // many were asked (a 20 MB picture is about 27 MB of base64 each time). What a read brings is kept only if that file is still wanted.
  const wanted = useRef("");
  const flights = useRef(new Map<string, { again: boolean }>());
  const reread = useRef<() => void>(() => {});
  const touched = useRef(false); // an agent changed this very file since the last read
  const key = `${session.id}\n${path}`;
  useEffect(() => {
    wanted.current = key;
    touched.current = false;
    const read = () => {
      const flight = flights.current.get(key);
      if (flight) {
        flight.again = true;
        return;
      }
      const mine = { again: false };
      flights.current.set(key, mine);
      api
        .filesRead(session.id, path)
        .then(
          (body): Shown => ({ key: path, read: body }),
          (e): Shown => ({ key: path, error: describeError(e) }),
        )
        .then(result => {
          flights.current.delete(key);
          if (wanted.current !== key) return;
          setShown(result);
          if (mine.again) read();
        });
    };
    reread.current = read;
    read();
    return () => {
      if (wanted.current === key) wanted.current = "";
    };
  }, [api, session.id, path, key, attempt]);

  useEffect(
    () =>
      api.on("transcript-appended", ({ session_id, item }) => {
        if (session_id === session.id && item.event.type === "file_changed" && isSameFile(item.event.path, path, session.cwd)) touched.current = true;
      }),
    [api, session.id, session.cwd, path],
  );

  // What the agent writes shows up (S-DT-7): a text file is read again with every status of the worktree. A picture is big, so
  // it is read again only when the status says something about it: the agent named it, or its own line in the status changed.
  const line = status?.files.find(f => f.path === path);
  const sign = line ? `${line.index}${line.worktree}${line.renamed_from ?? ""}` : "";
  const before = useRef({ status, sign });
  const picture = isImage(path) || (shown !== null && shown.key === path && "read" in shown && shown.read.body.type === "image");
  useEffect(() => {
    const last = before.current;
    before.current = { status, sign };
    if (last.status === status) return; // not a new status: another file was opened
    const concerns = touched.current || last.sign !== sign;
    touched.current = false;
    if (concerns || !picture) reread.current();
  }, [status, sign, picture]);

  const slash = path.lastIndexOf("/") + 1;
  const name = path.slice(slash);
  const current = shown !== null && shown.key === path ? shown : null;
  const label = t("files.contents", { name });
  const openInEditor = () => void api.openInEditorAt(session.host_id, absolutePath(session.cwd, path), 1).catch(e => flash(describeError(e)));

  const refuse = (text: string) => (
    <div className="fv-refuse">
      <p>{text}</p>
    </div>
  );

  function body() {
    if (current === null) return <p className="fv-note">{t("files.reading")}</p>;
    if ("error" in current) {
      return (
        <ErrorState size="page" title={t("error.fileLoad")} error={current.error}
          onRetry={() => { setShown(null); setAttempt(n => n + 1); }} />
      );
    }
    const { body, size } = current.read;
    if (body.type === "text") {
      if (!isMarkdown(path)) return <CodeView text={body.text} label={label} />;
      return (
        <div className="fv-doc" role="region" aria-label={label} tabIndex={0}>
          <div className="md fv-md">
            <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
              {body.text}
            </ReactMarkdown>
          </div>
        </div>
      );
    }
    if (body.type === "image") {
      // keyed by the path: another picture starts fitted again, the same one read again keeps its zoom
      return <ImageView key={path} name={name} label={label} mime={body.mime} data={body.data} size={size} language={language} failed={refuse(t("files.imageFailed", { size: formatSize(size, language) }))} />;
    }
    const why = body.type === "binary" ? "files.binary" : isImage(path) ? "files.imageTooLarge" : "files.tooLarge";
    return refuse(t(why, { size: formatSize(size, language) }));
  }

  return (
    <div className="vw">
      <ViewerBar>
        <Tooltip content={path}>
        <span className="fv-path" tabIndex={0} aria-label={path}>
          {slash > 0 ? <span className="dir">{path.slice(0, slash)}</span> : null}
          <span className="name">{name}</span>
        </span>
        </Tooltip>
        <div className="file-actions">
          <Tooltip content={t("details.openCode")}><button aria-label={t("details.openCode")} onClick={openInEditor}><Icon name="code" size={16} /></button></Tooltip>
          {session.host_id === "local" && <Tooltip content={t("next.changes.folder")}>
            <button aria-label={t("next.changes.folder")} onClick={() => void api.openFolder(slash ? absolutePath(session.cwd, path.slice(0, slash - 1)) : session.cwd).catch(e => flash(describeError(e)))}>
              <Icon name="folder" size={16} />
            </button>
          </Tooltip>}
        </div>
      </ViewerBar>
      {body()}
    </div>
  );
}
