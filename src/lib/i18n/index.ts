import { invoke } from "@tauri-apps/api/core";
import { isLanguage, LANGUAGES, type Language } from "./languages";

/**
 * The interface is written in Turkish and the Turkish text is also the key: `t("Sıradaki: {0}", name)`.
 * In every other language a dictionary gives the words, a text that is missing there stays Turkish.
 *
 * A dictionary text can choose by number, `{0:song|songs}`. How many texts there are to choose from
 * depends on the language, see `plurals` in languages.ts. A word with two meanings gets a hint for
 * the dictionary, `t("Açık#tema")`, which is never shown.
 *
 * The language is fixed while a page is open, so texts can also be in constants.
 */

/** "auto" is the language of the computer. */
export type LanguageChoice = Language | "auto";

const KEY = "spox-language-choice";
/** Up to 0.4.2: the language itself, which Spox had often picked without asking. */
const OLD_KEY = "spox-language";

export let languageChoice: LanguageChoice = "auto";
/** The language of the computer, or English if Spox does not speak it. */
export let systemLanguage: Language = "en";
export let language: Language = "tr";

/** For dates, numbers and sorting. */
export let locale = LANGUAGES.tr.locale;

/** Which way the pointer moves to get further along a row: to the left in Arabic. */
export let onward: 1 | -1 = 1;

let plurals = new Intl.PluralRules("tr");

const isTauri = () => "__TAURI_INTERNALS__" in window;

async function readSystemLanguage(): Promise<Language> {
  // The page only knows the language of its browser, which can be another one.
  const found: unknown = isTauri() ? await invoke("get_system_language").catch(() => null) : null;
  if (isLanguage(found)) return found;
  return navigator.languages.map((tag) => tag.split("-")[0]).find(isLanguage) ?? "en";
}

/** Someone who had a language that is not the one of the computer keeps it. */
function readChoice(): LanguageChoice {
  try {
    const saved = localStorage.getItem(KEY);
    if (saved === "auto" || isLanguage(saved)) return saved;
    const old = localStorage.getItem(OLD_KEY);
    // English was also what everyone got whose language was not there yet.
    const picked = old === "tr" || (old === "en" && systemLanguage === "tr");
    const choice = picked && old !== systemLanguage ? old : "auto";
    localStorage.setItem(KEY, choice);
    localStorage.removeItem(OLD_KEY);
    return choice;
  } catch {
    return "auto";
  }
}

/** 50 as "%50", "50%" or "50 %". */
export const percent = (value: number | string) =>
  (Number(value) / 100).toLocaleString(locale, { style: "percent", maximumFractionDigits: 1 });

let words: Record<string, string> = {};
/** Texts of the engine with a gap in them, which arrive already filled in. */
let patterns: { match: RegExp; text: string }[] | null = null;
let engineWords: Record<string, string> = {};

const pages = import.meta.glob<Record<string, string>>("./*/page.json", { import: "default" });
const engines = import.meta.glob<Record<string, string>>("./*/engine.json", { import: "default" });

/** Has to be done before the first component is loaded. */
export async function loadLanguage() {
  systemLanguage = await readSystemLanguage();
  languageChoice = readChoice();
  language = languageChoice === "auto" ? systemLanguage : languageChoice;
  const info = LANGUAGES[language];
  locale = info.locale;
  plurals = new Intl.PluralRules(locale);
  onward = info.rtl ? -1 : 1;
  document.documentElement.lang = language === "zh" ? "zh-Hans" : language;
  document.documentElement.dir = info.rtl ? "rtl" : "ltr";
  // The mini player is a page of its own.
  window.addEventListener("storage", (e) => {
    if (e.key === KEY && e.newValue && e.newValue !== languageChoice) location.reload();
  });
  if (isTauri()) void invoke("set_language", { language });
  if (language === "tr") return;
  [words, engineWords] = await Promise.all([
    pages[`./${language}/page.json`](),
    engines[`./${language}/engine.json`](),
  ]);
}

/** Loads the page again, because texts are also in constants. The music goes on in the engine. */
export function setLanguage(next: LanguageChoice) {
  if (next === languageChoice) return;
  localStorage.setItem(KEY, next);
  location.reload();
}

/** A name in Latin letters would pull the signs around it to the wrong side of an Arabic text. */
const apart = (value: unknown) =>
  typeof value === "string" && LANGUAGES[language].rtl ? `\u2068${value}\u2069` : String(value ?? "");

function fill(text: string, args: unknown[]): string {
  return text.replace(/\{(\d+)(?::([^}]*))?\}/g, (_, at: string, forms?: string) => {
    const value = args[Number(at)];
    if (forms === undefined) return apart(value);
    const choices = forms.split("|");
    const chosen = LANGUAGES[language].plurals.indexOf(plurals.select(Number(value)));
    return choices[chosen] ?? choices[choices.length - 1];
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
