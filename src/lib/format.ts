import { t } from "./i18n";

/** 3:07 */
export function songTime(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(total / 60)}:${(total % 60).toString().padStart(2, "0")}`;
}

/** How long all of the songs take together. */
export function totalTime(tracks: { durationMs: number }[]): string {
  const minutes = Math.round(tracks.reduce((sum, track) => sum + track.durationMs, 0) / 60_000);
  if (minutes <= 0) return "";
  if (minutes < 60) return t("{0} dk", minutes);
  return t("{0} sa {1} dk", Math.floor(minutes / 60), minutes % 60);
}

export function timeAgo(timestamp: number): string {
  const minutes = Math.max(0, Math.floor((Date.now() - timestamp) / 60_000));
  if (minutes < 1) return t("Az önce");
  if (minutes < 60) return t("{0} dk önce", minutes);
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return t("{0} sa önce", hours);
  return t("{0} gün önce", Math.floor(hours / 24));
}

export function fileSize(bytes: number): string {
  if (bytes <= 0) return "0 MB";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.ceil(bytes / 1024)} KB`;
}
