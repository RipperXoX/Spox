// Every text that is shown needs an English one: `t("…")` on the page, `tr("…")` in the engine.
// The other languages need everything the English dictionaries have, with the same gaps.
import fs from "node:fs";
import { LANGUAGES } from "../src/lib/i18n/languages.ts";

const read = (language, part) => {
  const file = `src/lib/i18n/${language}/${part}.json`;
  return fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")) : {};
};
let wrong = 0;
const complain = (text) => {
  console.error(text);
  wrong += 1;
};

function checkCode(folder, ending, call, part) {
  const words = read("en", part);
  const files = fs.readdirSync(folder, { recursive: true }).filter((name) => ending.test(name));
  for (const file of files) {
    for (const [, text] of fs.readFileSync(`${folder}/${file}`, "utf8").matchAll(call)) {
      const key = JSON.parse(`"${text}"`);
      if (words[key] === undefined) complain(`${folder}/${file}: no English text for "${key}"`);
    }
  }
}

/** Languages written without spaces: a text there may drop the one at its end. */
const WITHOUT_SPACES = ["zh", "ja"];

/** Which values a text shows. One that only chooses a plural may be missing. */
const gaps = (text) => [...new Set([...text.matchAll(/\{(\d+)\}/g)].map(([, at]) => at))].sort().join();

function checkLanguage(language, part) {
  const english = read("en", part);
  const words = read(language, part);
  const forms = LANGUAGES[language].plurals.length + 1;
  for (const [key, text] of Object.entries(english)) {
    const translated = words[key];
    if (!translated?.trim()) {
      complain(`${language}/${part}: no text for "${key}"`);
      continue;
    }
    if (gaps(translated) !== gaps(text)) complain(`${language}/${part}: other gaps in "${translated}" than in "${text}"`);
    const spaced = (word) => `${/^\s/.test(word)}${/\s$/.test(word)}`;
    if (spaced(text) !== spaced(translated) && !WITHOUT_SPACES.includes(language))
      complain(`${language}/${part}: space missing at an end of "${translated}"`);
    for (const [gap, choices] of translated.matchAll(/\{\d+:([^}]*)\}/g))
      if (choices.split("|").length !== forms) complain(`${language}/${part}: ${gap} needs ${forms} texts`);
  }
  for (const key of Object.keys(words)) if (!(key in english)) complain(`${language}/${part}: "${key}" is not used`);
}

checkCode("src", /\.(svelte|ts)$/, /\bt\("((?:[^"\\]|\\.)*)"/g, "page");
checkCode("src-tauri/src", /\.rs$/, /\btr(?:_with)?\(\s*"((?:[^"\\]|\\.)*)"/g, "engine");
for (const language of Object.keys(LANGUAGES)) {
  if (language === "tr" || language === "en") continue;
  checkLanguage(language, "page");
  checkLanguage(language, "engine");
}
if (wrong > 0) {
  console.error(`${wrong} texts to repair`);
  process.exit(1);
}
