// The still first frame of an animated background (S-BG-6, spec 2.7): the Settings thumbnail shows it and the layer
// shows it while the animation is paused (BG-U4 reuses this module).
//
// There is one wallpaper at a time, so there is one cached still. Asking for another file revokes the previous
// still, `dropFirstFrame` revokes it when the wallpaper goes away, and nobody else revokes it. A failure is cached
// too: it is logged once and not retried for the same file name (the name is unique per import).

type Entry = { file: string; still: Promise<string | null>; objectUrl: string | null };
let entry: Entry | null = null;

/** fetch -> blob -> createImageBitmap (frame 0) -> canvas -> WebP blob -> object URL. Null when the file was replaced meanwhile. */
async function decode(url: string, isCurrent: () => boolean): Promise<string | null> {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const blob = await response.blob();
  if (!isCurrent()) return null;
  const bitmap = await createImageBitmap(blob);
  try {
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("no 2d canvas");
    context.drawImage(bitmap, 0, 0);
    const still = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, "image/webp", 0.85));
    if (!still) throw new Error("the canvas could not encode the frame");
    return isCurrent() ? URL.createObjectURL(still) : null;
  } finally {
    bitmap.close();
  }
}

function forget(): void {
  if (entry?.objectUrl) URL.revokeObjectURL(entry.objectUrl);
  entry = null;
}

/**
 * The first frame of `file` (served at `url`) as an object URL, made once; `null` when it cannot be made (logged once)
 * or when `file` was replaced before it was ready. Callers share one promise per file name.
 */
export function firstFrame(file: string, url: string): Promise<string | null> {
  if (entry?.file === file) return entry.still;
  forget();
  const mine: Entry = { file, objectUrl: null, still: Promise.resolve(null) };
  entry = mine;
  mine.still = decode(url, () => entry === mine).then(
    objectUrl => {
      if (entry !== mine) { if (objectUrl) URL.revokeObjectURL(objectUrl); return null; }
      mine.objectUrl = objectUrl;
      return objectUrl;
    },
    (error: unknown) => {
      if (entry === mine) console.warn("could not make the first frame of the background", error);
      return null;
    },
  );
  return mine.still;
}

/** The wallpaper was removed or is no longer animated: revoke the still. */
export function dropFirstFrame(): void {
  forget();
}
