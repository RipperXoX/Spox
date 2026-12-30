import turkish from "../../RELEASE_NOTES.tr.md?raw";
import english from "../../RELEASE_NOTES.md?raw";
import { language } from "./i18n";

export interface ReleaseItem {
  title: string;
  text: string;
}

/** The release page has both languages, the Turkish text inside `<details>` (see release.yml). */
export function notesInLanguage(page: string): string {
  const [english, turkish] = page.split("<details>");
  if (language !== "tr" || !turkish) return english.trim();
  return turkish.replace(/<summary>.*<\/summary>/, "").replace("</details>", "").trim();
}

/**
 * Reads the notes of the release page, what is new apart from what was repaired. How to install it
 * is no news for someone who has it.
 */
export function readReleaseNotes(markdown = language === "tr" ? turkish : english): {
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
      section = /Kurulumu|^### Install /.test(line) ? null : /Düzeltme|Fixes/.test(line) ? fixes : news;
    } else if (line.startsWith("- ")) {
      const text = line.slice(2).replaceAll("`", "");
      const [, title, rest] = /^\*\*(.+?):?\*\*:?\s*(.*)$/.exec(text) ?? [null, "", text];
      section?.push({ title, text: rest.replaceAll("**", "") });
    }
  }
  return { headline: headline.trim(), news, fixes };
}
