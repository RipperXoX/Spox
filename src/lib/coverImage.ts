/** Turns a picked or pasted picture into a playlist cover. */

const COVER_SIZE = 640;
const MAX_FILE_BYTES = 25 * 1024 * 1024;

/** Crops to a centered square and returns a JPEG data URL. Reads whatever the browser can show. */
export async function toCoverImage(file: Blob): Promise<string> {
  if (file.size > MAX_FILE_BYTES) throw new Error("Görsel 25 MB'dan küçük olmalı.");
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(file);
  } catch {
    throw new Error("Bu dosya görsel olarak açılamadı. JPG, PNG veya WebP dene.");
  }
  try {
    const side = Math.min(bitmap.width, bitmap.height);
    const canvas = document.createElement("canvas");
    canvas.width = COVER_SIZE;
    canvas.height = COVER_SIZE;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Görsel hazırlanamadı.");
    // JPEG has no transparency, which would turn black.
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, COVER_SIZE, COVER_SIZE);
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(
      bitmap,
      (bitmap.width - side) / 2,
      (bitmap.height - side) / 2,
      side,
      side,
      0,
      0,
      COVER_SIZE,
      COVER_SIZE
    );
    return canvas.toDataURL("image/jpeg", 0.92);
  } finally {
    bitmap.close();
  }
}

/** The picture in a paste, if there is one. */
export function pastedImage(e: ClipboardEvent): File | null {
  return [...(e.clipboardData?.files ?? [])].find((f) => f.type.startsWith("image/")) ?? null;
}
