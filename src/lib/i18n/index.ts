/**
 * The interface is written in Turkish and the Turkish text is also the key: `t("Sıradaki: {0}", name)`.
 * In English the dictionary gives the words, a text that is missing there stays Turkish.
 *
 * A dictionary text can choose by number, `{0:song|songs}`. A word with two meanings gets a hint for
 * the dictionary, `t("Açık#tema")`, which is never shown.
 *
 * The language is fixed while a page is open, so texts can also be in constants.
 */

export type Language = "tr" | "en";

const KEY = "spox-language";

export const LANGUAGES: { value: Language; label: string }[] = [
  { value: "tr", label: "Türkçe" },
  { value: "en", label: "English" },
];

/** Someone who used Spox before there was a choice keeps Turkish. */
function chosenLanguage(): Language {
  try {
    const saved = localStorage.getItem(KEY);
    if (saved === "tr" || saved === "en") return saved;
    const language = localStorage.length > 0 || navigator.language.startsWith("tr") ? "tr" : "en";
    localStorage.setItem(KEY, language);
    return language;
  } catch {
    return "tr";
  }
}

export const language = chosenLanguage();

/** For dates, numbers and sorting. */
export const locale = language === "en" ? "en-GB" : "tr";

/** 50 as "%50" or "50%". */
export const percent = (value: number | string) => (language === "en" ? `${value}%` : `%${value}`);

let words: Record<string, string> = {};
/** Texts of the engine with a gap in them, which arrive already filled in. */
let patterns: { match: RegExp; text: string }[] | null = null;
let engineWords: Record<string, string> = {};

/** Has to be done before the first component is loaded. */
export async function loadLanguage() {
  document.documentElement.lang = language;
  // The mini player is a page of its own.
  window.addEventListener("storage", (e) => {
    if (e.key === KEY && e.newValue && e.newValue !== language) location.reload();
  });
  if (language === "tr") return;
  const [page, engine] = await Promise.all([import("./en.json"), import("./en-engine.json")]);
  words = page.default;
  engineWords = engine.default;
}

/** Loads the page again, because texts are also in constants. The music goes on in the engine. */
export function setLanguage(next: Language) {
  if (next === language) return;
  localStorage.setItem(KEY, next);
  location.reload();
}

function fill(text: string, args: unknown[]): string {
  return text.replace(/\{(\d+)(?::([^|}]*)\|([^}]*))?\}/g, (_, at: string, one?: string, many?: string) => {
    const value = args[Number(at)];
    if (one === undefined || many === undefined) return String(value ?? "");
    return Number(value) === 1 ? one : many;
  });
}

export function t(text: string, ...args: unknown[]): string {
  const found = words[text] ?? text.replace(/#[a-z]+$/, "");
  return args.length > 0 ? fill(found, args) : found;
}

function readPatterns() {
  return Object.entries(engineWords)
    .filter(([key]) => /\{\d+\}/.test(key))
    .sort(([a], [b]) => b.length - a.length)
    .map(([key, text]) => ({
      match: new RegExp(
        `^${key
          .split(/\{\d+\}/)
          .map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
          .join("(.*?)")}$`,
        "s"
      ),
      text,
    }));
}

/** A text that the engine wrote, for example an error. One that it does not know stays as it is. */
export function fromEngine(text: string): string {
  if (language === "tr" || !text) return text;
  const found = engineWords[text] ?? words[text];
  if (found) return found;
  patterns ??= readPatterns();
  for (const { match, text: translated } of patterns) {
    const parts = match.exec(text)?.slice(1);
    // A gap can hold another text of the engine, such as the reason of an error.
    if (parts) return fill(translated, parts.map((part) => (part === text ? part : fromEngine(part))));
  }
  return text;
}
