/** What the pictures to share have in common, and how they leave Spox. */

import { errorMessage } from "./errorMessage";
import { t } from "./i18n";
import { cachedCoverUrl } from "./ipc/commands";
import { showDownloadedFile } from "./ipc/lists";
import { saveRecapImage } from "./ipc/recap";
import { spotifyStore } from "./stores/spotify.svelte";

export const FONT = '"Segoe UI Variable Display", "Segoe UI", -apple-system, "Helvetica Neue", sans-serif';

export function loadCover(url: string | null | undefined, size = 160): Promise<HTMLImageElement | null> {
  if (!url) return Promise.resolve(null);
  return new Promise((resolve) => {
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = cachedCoverUrl(url, size) ?? url;
  });
}

/** Mixes the colour with black, so that white text is readable on it. */
export function shade(hex: string, light: number): string {
  const part = (at: number) => Math.round(parseInt(hex.slice(at, at + 2), 16) * light);
  return `rgb(${part(1)}, ${part(3)}, ${part(5)})`;
}

/** Shortens the text until it fits. The font has to be set. */
export function clipped(ctx: CanvasRenderingContext2D, text: string, max: number): string {
  let shown = text;
  while (shown.length > 1 && ctx.measureText(shown).width > max) {
    shown = `${shown.replace(/…$/, "").slice(0, -1).trimEnd()}…`;
  }
  return shown;
}

function pngOf(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error(t("Görsel hazırlanamadı.")))), "image/png");
  });
}

function base64Of(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1]);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

/** Copies the picture, or puts it into the downloads folder under this name. */
export async function shareCard(canvas: HTMLCanvasElement, saveAs: string | null) {
  try {
    const png = await pngOf(canvas);
    if (saveAs === null) {
      await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
      spotifyStore.showToast(t("Kart kopyalandı, istediğin yere yapıştır"));
      return;
    }
    const path = await saveRecapImage(saveAs, await base64Of(png));
    spotifyStore.showToast(t("Kart İndirilenler klasörüne kaydedildi"), {
      label: t("Göster"),
      run: () => void showDownloadedFile(path).catch((err) => spotifyStore.showToast(errorMessage(err))),
    });
  } catch (err) {
    spotifyStore.showToast(errorMessage(err));
  }
}
