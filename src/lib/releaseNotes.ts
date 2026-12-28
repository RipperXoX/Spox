import turkish from "../../RELEASE_NOTES.md?raw";
import english from "./i18n/release-notes-en.md?raw";
import { language } from "./i18n";

export interface ReleaseItem {
  title: string;
  text: string;
}

/**
 * Reads the notes of the release page, what is new apart from what was repaired. How to install it
 * is no news for someone who has it.
 */
export function readReleaseNotes(markdown = language === "en" ? english : turkish): {
  headline: string;
  news: ReleaseItem[];
  fixes: ReleaseItem[];
} {
  let headline = "";
  const news: ReleaseItem[] = [];
  const fixes: ReleaseItem[] = [];
  let section: ReleaseItem[] | null = null;
  for (const line of markdown.split(/\r?\n/)) {
    if (line.startsWith("## ")) {
      headline = line.slice(3).split(" — ")[1] ?? "";
    } else if (line.startsWith("### ")) {
      section = /Kurulumu/.test(line) ? null : /Düzeltme|Fixes/.test(line) ? fixes : news;
    } else if (line.startsWith("- ")) {
      const text = line.slice(2).replaceAll("`", "");
      const [, title, rest] = /^\*\*(.+?):?\*\*:?\s*(.*)$/.exec(text) ?? [null, "", text];
      section?.push({ title, text: rest.replaceAll("**", "") });
    }
  }
  return { headline: headline.trim(), news, fixes };
}
