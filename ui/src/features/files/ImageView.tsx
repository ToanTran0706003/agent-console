import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useT } from "../../i18n";
import { useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { formatSize } from "./tree";
import type { UiLanguage } from "../../i18n";

const MIN_ZOOM = 0.05;
const MAX_ZOOM = 16;
/** One press of a zoom button or key; the wheel takes smaller steps. */
const STEP = 1.25;
const WHEEL_STEP = 1.1;
const clamp = (zoom: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));

/**
 * The picture's bytes (base64, from the core) as an address an `<img>` can load. A blob, not text put in the page: an svg
 * is only ever drawn by an `<img>`, which runs no script and loads nothing from the network, whatever the file holds.
 * `null` until the address exists; `failed` when the bytes are not a base64 text at all.
 */
function usePictureUrl(mime: string, data: string, given?: string): { url: string | null; failed: boolean } {
  const [state, setState] = useState<{ url: string | null; failed: boolean }>({ url: given ?? null, failed: false });
  useEffect(() => {
    if (given) return setState({ url: given, failed: false });
    let url: string;
    try {
      const binary = atob(data);
      const bytes = new Uint8Array(binary.length);
      for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
      url = URL.createObjectURL(new Blob([bytes], { type: mime }));
    } catch {
      setState({ url: null, failed: true });
      return;
    }
    setState({ url, failed: false });
    return () => URL.revokeObjectURL(url);
  }, [mime, data, given]);
  return state;
}

/**
 * A picture of the session's folder in the main area (S-DT-9): drawn by an `<img>` on a checkerboard, fitted to the window
 * until the user zooms. The buttons, Ctrl+wheel over the picture and Ctrl + - 0 anywhere while it shows (they are the
 * picture's then, not the interface scale's) zoom it; 100% and the fit are one toggle. The size in pixels is what the
 * browser decoded, so it is also right for an svg. When the picture cannot be decoded, `failed` is shown instead.
 */
export function ImageView(props: { name: string; label: string; mime: string; data: string; size: number; language: UiLanguage; failed: ReactNode; /** An address made elsewhere (the chat's cache, S-IMG-4); it is not revoked here. */ url?: string; /** Inside a dialog: Ctrl + - 0 still work over it. */ inDialog?: boolean }) {
  const { name, label, mime, data, size, language } = props;
  const t = useT();
  const { url, failed: unreadable } = usePictureUrl(mime, data, props.url);
  const [broken, setBroken] = useState(false);
  const [natural, setNatural] = useState<{ w: number; h: number; known: boolean } | null>(null);
  /** `null` is the fit; otherwise the zoom, 1 being the picture's own size. */
  const [zoom, setZoom] = useState<number | null>(null);
  /** The zoom the fit comes to now, read off the picture once it is drawn. */
  const [fit, setFit] = useState(1);
  const [, redraw] = useState(0);
  const stage = useRef<HTMLDivElement>(null);
  const img = useRef<HTMLImageElement>(null);
  const failed = unreadable || broken;
  useEffect(() => setBroken(false), [data]);

  const now = zoom ?? fit;
  const zoomBy = useCallback((step: number, direction: 1 | -1) => setZoom(clamp((zoom ?? fit) * (direction > 0 ? step : 1 / step))), [zoom, fit]);

  // the fit changes with the window and with what is decoded: read it back from the drawn picture
  useLayoutEffect(() => {
    const el = img.current;
    if (zoom !== null || !el || !natural || el.clientWidth === 0) return;
    const next = el.clientWidth / natural.w;
    setFit(before => (Math.abs(before - next) < 0.0005 ? before : next));
  });
  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    const observer = new ResizeObserver(() => redraw(n => n + 1));
    observer.observe(el);
    return () => observer.disconnect();
  }, [failed]);
  // Ctrl+wheel zooms: React's own wheel handler is passive and could not stop the page's zoom. Put on again after each render so it sees the latest zoom.
  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      zoomBy(WHEEL_STEP, e.deltaY < 0 ? 1 : -1);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [zoomBy, failed]);
  // priority: before the interface scale's Ctrl + - 0 (App); allowInInput: those work in the filter box too
  const keys = { priority: true, allowInInput: true, enabled: !failed, allowWithOverlay: props.inDialog };
  useHotkey("mod+=", () => zoomBy(STEP, 1), keys);
  useHotkey("mod+-", () => zoomBy(STEP, -1), keys);
  useHotkey("mod+0", () => setZoom(null), keys);

  if (failed) return props.failed;
  const sizeText = formatSize(size, language);
  return (
    <>
      <div className="iv-bar" role="group" aria-label={t("files.imageControls")}>
        <Tooltip content={t("files.zoomOut")}>
          <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("files.zoomOut")} disabled={now <= MIN_ZOOM} onClick={() => zoomBy(STEP, -1)}>
            <Icon name="zoom-out" size={14} />
          </button>
        </Tooltip>
        <output className="iv-level" aria-label={t("files.zoomLevel")}>{Math.round(now * 100)}%</output>
        <Tooltip content={t("files.zoomIn")}>
          <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("files.zoomIn")} disabled={now >= MAX_ZOOM} onClick={() => zoomBy(STEP, 1)}>
            <Icon name="zoom-in" size={14} />
          </button>
        </Tooltip>
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => setZoom(zoom === null ? 1 : null)}>
          {t(zoom === null ? "files.zoomActual" : "files.zoomFit")}
        </button>
        <span className="iv-info">{natural?.known ? t("files.imageInfo", { w: String(natural.w), h: String(natural.h), size: sizeText }) : t("files.imageSize", { size: sizeText })}</span>
      </div>
      {/* no context menu over the picture: its "open image in a new window" would make a top-level document of a blob (an svg's, with its scripts) */}
      {/* data-wheel-zoom: the window's Ctrl + wheel interface scale (App, M20-T26) leaves events over this stage to the handler above */}
      <div className="iv-stage" ref={stage} role="region" aria-label={label} tabIndex={0} data-wheel-zoom onContextMenu={e => e.preventDefault()}>
        {url ? (
          <img
            ref={img}
            className={zoom === null ? "iv-img" : "iv-img zoomed"}
            src={url}
            alt={name}
            draggable={false}
            style={zoom !== null && natural ? { width: natural.w * zoom, height: natural.h * zoom, imageRendering: zoom >= 2 ? "pixelated" : "auto" } : undefined}
            onLoad={e => {
              const el = e.currentTarget;
              setNatural(el.naturalWidth > 0 && el.naturalHeight > 0 ? { w: el.naturalWidth, h: el.naturalHeight, known: true } : { w: el.clientWidth || 300, h: el.clientHeight || 150, known: false });
            }}
            onError={() => setBroken(true)}
          />
        ) : null}
      </div>
    </>
  );
}
