import { fromEngine } from "./i18n";

/** The text to show for a thrown value. Tauri commands throw plain strings, the browser throws Errors. */
export function errorMessage(err: unknown): string {
  return fromEngine(err instanceof Error ? err.message : String(err));
}
