// Every text that is shown needs an English one: `t("…")` on the page, `tr("…")` in the engine.
import fs from "node:fs";

function filesIn(folder, ending) {
  return fs
    .readdirSync(folder, { recursive: true })
    .map((name) => `${folder}/${name}`)
    .filter((name) => ending.test(name));
}

function check(folder, ending, call, dictionary) {
  const words = JSON.parse(fs.readFileSync(dictionary, "utf8"));
  let missing = 0;
  for (const file of filesIn(folder, ending)) {
    for (const [, text] of fs.readFileSync(file, "utf8").matchAll(call)) {
      const key = JSON.parse(`"${text}"`);
      if (words[key] !== undefined) continue;
      console.error(`${file}: no English text for "${key}"`);
      missing += 1;
    }
  }
  return missing;
}

const missing =
  check("src", /\.(svelte|ts)$/, /\bt\("((?:[^"\\]|\\.)*)"/g, "src/lib/i18n/en.json") +
  check("src-tauri/src", /\.rs$/, /\btr(?:_with)?\(\s*"((?:[^"\\]|\\.)*)"/g, "src/lib/i18n/en-engine.json");
if (missing > 0) process.exit(1);
