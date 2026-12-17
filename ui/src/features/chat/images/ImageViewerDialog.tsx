import { useMemo, useState, type KeyboardEvent } from "react";
import type { TranscriptItem } from "../../../bindings/TranscriptItem";
import { useT } from "../../../i18n";
import { useApi } from "../../../ipc/context";
import { describeError } from "../../../ipc/errorText";
import { useSessions } from "../../../state/sessions";
import { useTranscript } from "../../../state/transcript";
import { useUi } from "../../../state/ui";
import { flash } from "../../../ui/flash";
import { Icon } from "../../../ui/Icon";
import { Modal } from "../../../ui/Modal";
import { Tooltip } from "../../../ui/Tooltip";
import { ImageView } from "../../files/ImageView";
import "../../files/files.css";
import { baseName } from "../MessageBubble";
import { localSource } from "./ChatPictures";
import { imageCache, keyOf, useChatImage } from "./useChatImage";
import { useImageViewer } from "./viewer";

const NONE: TranscriptItem[] = [];
const MARKDOWN_IMAGE = /!\[[^\]]*\]\(\s*<?([^)\s>]+)>?/g;

/** Every picture the transcript names, in its order: sent attachments, files a Read call opened, Markdown images. */
export function picturesOf(items: TranscriptItem[], cwd: string | undefined): string[] {
  const read = new Map<string, string>();
  const ok = new Set<string>();
  const out: string[] = [];
  for (const { event } of items) {
    if (event.type === "user_message") out.push(...event.attachments);
    else if (event.type === "tool_started" && event.name === "Read") {
      const path = (event.input as { file_path?: unknown } | null)?.file_path;
      if (typeof path === "string") { read.set(event.id, path); out.push(path); }
    } else if (event.type === "tool_finished" && event.ok) ok.add(event.id);
    else if (event.type === "assistant_text") {
      for (const match of event.text.matchAll(MARKDOWN_IMAGE)) {
        const path = localSource(match[1] ?? "", cwd);
        if (path) out.push(path);
      }
    }
  }
  const failedReads = new Set([...read].filter(([id]) => !ok.has(id)).map(([, path]) => path));
  return [...new Set(out.filter(path => !failedReads.has(path)))];
}

/** Draws the shown picture into a PNG, for the clipboard. */
export async function pngOf(url: string): Promise<Blob> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const canvas = document.createElement("canvas");
  canvas.width = img.naturalWidth;
  canvas.height = img.naturalHeight;
  canvas.getContext("2d")?.drawImage(img, 0, 0);
  return new Promise((resolve, reject) => canvas.toBlob(blob => (blob ? resolve(blob) : reject(new Error("the picture could not be drawn"))), "image/png"));
}

/** S-IMG-4: the picture of this session the viewer was asked to show, in a dialog. */
export function ImageViewerDialog({ sessionId }: { sessionId: string }) {
  const open = useImageViewer(s => s.open);
  if (open?.sessionId !== sessionId) return null;
  return <Viewer key={open.path} sessionId={sessionId} start={open.path} />;
}

function Viewer({ sessionId, start }: { sessionId: string; start: string }) {
  const t = useT();
  const api = useApi();
  const language = useUi(s => s.language);
  const items = useTranscript(s => s.bySession[sessionId]) ?? NONE;
  const cwd = useSessions(s => s.byId[sessionId]?.cwd);
  // the pictures the transcript has shown (ready in the cache), so ← → never lands on a file chip
  const list = useMemo(() => {
    const shown = picturesOf(items, cwd).filter(path => imageCache.get(keyOf(sessionId, path))?.state === "ready");
    return shown.includes(start) ? shown : [start, ...shown];
  }, [items, cwd, sessionId, start]);
  const [path, setPath] = useState(start);
  const index = Math.max(0, list.indexOf(path));
  const { url, state, size } = useChatImage(sessionId, path, true);
  const name = baseName(path);
  const close = () => useImageViewer.getState().close();
  const step = (by: 1 | -1) => {
    const next = list[index + by];
    if (next) setPath(next);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.altKey || e.metaKey || e.target instanceof HTMLInputElement) return;
    if (e.key === "ArrowLeft") { e.preventDefault(); step(-1); }
    if (e.key === "ArrowRight") { e.preventDefault(); step(1); }
  };
  const fail = (error: unknown) => flash(describeError(error));
  async function copyPicture() {
    if (!url || !navigator.clipboard?.write || typeof ClipboardItem === "undefined") return flash(t("common.clipboardUnavailable"));
    try {
      await navigator.clipboard.write([new ClipboardItem({ "image/png": await pngOf(url) })]);
      flash(t("img.copied"));
    } catch (error) {
      fail(error);
    }
  }
  const action = (label: string, icon: Parameters<typeof Icon>[0]["name"], run: () => void) => (
    <Tooltip content={label}>
      <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={label} disabled={state !== "ready"} onClick={run}><Icon name={icon} size={16} /></button>
    </Tooltip>
  );
  return (
    <Modal title={name} onClose={close} closeLabel={t("common.close")} width={Math.min(1120, window.innerWidth - 64)}
      footer={<div className="img-viewer-foot">
        <Tooltip content={t("img.previous")}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("img.previous")} disabled={index === 0} onClick={() => step(-1)}><Icon name="chevl" size={16} /></button></Tooltip>
        <output className="img-viewer-count" aria-label={t("img.position")}>{t("img.counter", { n: index + 1, total: list.length })}</output>
        <Tooltip content={t("img.next")}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("img.next")} disabled={index >= list.length - 1} onClick={() => step(1)}><Icon name="chevr" size={16} /></button></Tooltip>
        <span className="img-viewer-gap" />
        {action(t("img.copy"), "copy", () => void copyPicture())}
        {action(t("img.openApp"), "external-link", () => void api.openFile(sessionId, path).catch(fail))}
        {action(t("img.reveal"), "folder", () => void api.revealFile(sessionId, path).catch(fail))}
      </div>}>
      <div className="img-viewer" onKeyDown={onKeyDown}>
        {state === "ready" && url ? (
          <ImageView key={path} name={name} label={t("img.open", { name })} url={url} mime="" data="" size={size ?? 0} language={language} inDialog
            failed={<p className="img-viewer-note">{t("error.code.image_refused")}</p>} />
        ) : state === "loading" ? <p className="img-viewer-note">{t("img.loading")}</p>
          : <p className="img-viewer-note">{t(state === "missing" ? "error.code.image_missing" : "error.code.image_refused")}</p>}
      </div>
    </Modal>
  );
}
