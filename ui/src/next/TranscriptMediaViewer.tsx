import { useMemo, useState, type KeyboardEvent } from "react";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { baseName } from "../features/chat/MessageBubble";
import { picturesOf, pngOf } from "../features/chat/images/ImageViewerDialog";
import { imageCache, keyOf, useChatImage } from "../features/chat/images/useChatImage";
import { useImageViewer } from "../features/chat/images/viewer";
import { ImageView } from "../features/files/ImageView";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useSessions } from "../state/sessions";
import { useTranscript } from "../state/transcript";
import { useUi } from "../state/ui";
import { Icon, type IconName } from "../ui/Icon";
import { Modal } from "../ui/Modal";
import { Tooltip } from "../ui/Tooltip";
import { flash } from "../ui/flash";
import { composing } from "../ui/hotkeys";
import "../features/files/files.css";

const noItems: TranscriptItem[] = [];

export function TranscriptMediaViewer({ sessionId, active }: { sessionId: string; active: boolean }) {
  const open = useImageViewer(s => s.open);
  if (!active || open?.sessionId !== sessionId) return null;
  return <Viewer key={open.path} sessionId={sessionId} start={open.path} />;
}

function Viewer({ sessionId, start }: { sessionId: string; start: string }) {
  const t = useT();
  const api = useApi();
  const language = useUi(s => s.language);
  const items = useTranscript(s => s.bySession[sessionId]) ?? noItems;
  const cwd = useSessions(s => s.byId[sessionId]?.cwd);
  const pictures = useMemo(() => {
    const shown = picturesOf(items, cwd).filter(path => imageCache.get(keyOf(sessionId, path))?.state === "ready");
    return shown.includes(start) ? shown : [start, ...shown];
  }, [items, cwd, sessionId, start]);
  const [path, setPath] = useState(start);
  const index = Math.max(0, pictures.indexOf(path));
  const { state, url, size } = useChatImage(sessionId, path, true);
  const name = baseName(path);
  const ready = state === "ready" && !!url;
  const fail = (error: unknown) => flash(describeError(error));
  function step(by: -1 | 1) {
    const next = pictures[index + by];
    if (next) setPath(next);
  }
  function onKeyDown(e: KeyboardEvent) {
    if (composing(e) || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    step(e.key === "ArrowLeft" ? -1 : 1);
  }
  async function copy() {
    if (!url || !navigator.clipboard?.write || typeof ClipboardItem === "undefined") {
      flash(t("common.clipboardUnavailable"));
      return;
    }
    try {
      await navigator.clipboard.write([new ClipboardItem({ "image/png": await pngOf(url) })]);
      flash(t("img.copied"));
    } catch (error) {
      fail(error);
    }
  }
  const action = (label: string, icon: IconName, run: () => void, unavailable = false) => (
    <Tooltip content={label}>
      <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={label} aria-disabled={unavailable}
        onClick={unavailable ? undefined : run}><Icon name={icon} size={16} /></button>
    </Tooltip>
  );
  const refused = <p className="img-viewer-note" role="alert">{t("error.code.image_refused")}</p>;
  return (
    <Modal title={name} onClose={() => useImageViewer.getState().close()} closeLabel={t("common.close")} width={1120}>
      <div className="transcript-media" onKeyDown={onKeyDown}>
        <div className="transcript-media-actions" role="toolbar" aria-label={t("m39b.transcript.mediaActions")}>
          <div className="transcript-media-nav">
            {action(t("img.previous"), "chevl", () => step(-1), index === 0)}
            <output className="img-viewer-count" aria-label={t("img.position")}>{t("img.counter", { n: index + 1, total: pictures.length })}</output>
            {action(t("img.next"), "chevr", () => step(1), index === pictures.length - 1)}
          </div>
          <div className="transcript-media-nav">
            {action(t("img.copy"), "copy", () => void copy(), !ready)}
            {action(t("img.openApp"), "external-link", () => void api.openFile(sessionId, path).catch(fail), !ready)}
            {action(t("img.reveal"), "folder", () => void api.revealFile(sessionId, path).catch(fail), !ready)}
          </div>
        </div>
        <div className="img-viewer">
          {ready ? <ImageView key={path} name={name} label={t("img.open", { name })} url={url} mime="" data="" size={size ?? 0}
            language={language} inDialog failed={refused} />
            : state === "loading" ? <p className="img-viewer-note" role="status">{t("img.loading")}</p>
              : state === "missing" ? <p className="img-viewer-note" role="alert">{t("error.code.image_missing")}</p>
                : refused}
        </div>
      </div>
    </Modal>
  );
}
