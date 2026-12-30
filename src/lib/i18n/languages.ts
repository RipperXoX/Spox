/**
 * The languages of Spox. `i18n.rs` has the same list. A new one also needs its two dictionaries,
 * which `node scripts/check-texts.mjs` compares with the English ones.
 */

export type Language = "tr" | "en" | "zh" | "hi" | "es" | "ar" | "fr" | "bn" | "pt" | "ru" | "id" | "de" | "ja";

interface LanguageInfo {
  /** Its own name, so that everyone finds theirs. */
  label: string;
  /** For dates, numbers and sorting. Digits stay the ones the player shows everywhere. */
  locale: string;
  /** Which plurals `{0:…|…}` lists. Any other number takes the last text. */
  plurals: Intl.LDMLPluralRule[];
  rtl?: boolean;
}

export const LANGUAGES: Record<Language, LanguageInfo> = {
  tr: { label: "Türkçe", locale: "tr", plurals: [] },
  en: { label: "English", locale: "en-GB", plurals: ["one"] },
  de: { label: "Deutsch", locale: "de", plurals: ["one"] },
  es: { label: "Español", locale: "es", plurals: ["one"] },
  fr: { label: "Français", locale: "fr", plurals: ["one"] },
  id: { label: "Bahasa Indonesia", locale: "id", plurals: [] },
  pt: { label: "Português (Brasil)", locale: "pt-BR", plurals: ["one"] },
  ru: { label: "Русский", locale: "ru", plurals: ["one", "few"] },
  ar: { label: "العربية", locale: "ar-u-nu-latn", plurals: ["few"], rtl: true },
  hi: { label: "हिन्दी", locale: "hi-u-nu-latn", plurals: ["one"] },
  bn: { label: "বাংলা", locale: "bn-u-nu-latn", plurals: [] },
  zh: { label: "简体中文", locale: "zh-CN", plurals: [] },
  ja: { label: "日本語", locale: "ja", plurals: [] },
};

/** How Spox greets when it opens. */
export const HELLO: Record<Language, string> = {
  tr: "Merhaba",
  en: "Hello",
  de: "Hallo",
  es: "Hola",
  fr: "Bonjour",
  id: "Halo",
  pt: "Olá",
  ru: "Привет",
  ar: "مرحبًا",
  hi: "नमस्ते",
  bn: "নমস্কার",
  zh: "你好",
  ja: "こんにちは",
};

export const isLanguage = (value: unknown): value is Language =>
  typeof value === "string" && Object.hasOwn(LANGUAGES, value);
