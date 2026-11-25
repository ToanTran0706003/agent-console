import { useRef } from "react";
import { useT } from "../../../i18n";
import { Icon } from "../../../ui/Icon";
import { Tooltip } from "../../../ui/Tooltip";
import { baseName } from "../MessageBubble";
import { useChatImage } from "./useChatImage";
import { useVisible } from "./useVisible";

/** A chat picture as a square tile (S-IMG-1, S-IMG-2): it keeps its size while loading; a click opens the viewer. */
export function ImageTile({ sessionId, path, size, onOpen, onRemove }: { sessionId: string; path: string; size: 56 | 80; onOpen(): void; onRemove?(): void }) {
  const t = useT();
  const ref = useRef<HTMLSpanElement>(null);
  const { url } = useChatImage(sessionId, path, useVisible(ref));
  const name = baseName(path);
  return (
    <span ref={ref} className="img-tile" style={{ width: size, height: size }}>
      <Tooltip content={name}>
        <button type="button" className="img-tile-open" aria-label={t("img.open", { name })} onClick={onOpen}>
          {url ? <img src={url} alt={name} draggable={false} /> : null}
        </button>
      </Tooltip>
      {onRemove ? (
        <Tooltip content={t("composer.remove_attachment", { name })}>
          <button type="button" className="img-tile-remove" aria-label={t("composer.remove_attachment", { name })} onClick={onRemove}>
            <Icon name="x" size={12} />
          </button>
        </Tooltip>
      ) : null}
    </span>
  );
}
