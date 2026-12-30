# Contributing to Spox

Thank you for helping. Issues and pull requests are best in English, Turkish is fine too.

## Reporting a problem or an idea

[Open an issue](https://github.com/RipperXoX/Spox/issues/new/choose) and pick the form that fits. Please look first whether someone has already reported it.

## Sending code

1. For anything larger than a small fix, open an issue first, so that nobody works for nothing.
2. Fork the repository and make a branch from `main`.
3. Set it up as described under [Development](README.md#development).
4. Keep a pull request to one subject, and say how you tried it.

Before you send it, these must pass. They also run on every pull request:

```bash
pnpm check
pnpm build
node scripts/librespot.mjs
cd src-tauri
cargo clippy -- -D warnings
cargo test --lib
```

Spox is meant to stay light. If a change adds a dependency, or something that runs all the time, please say why it is needed.

## Texts and translations

The texts in the code are Turkish and are also the keys of the dictionaries: `t("Ayarlar")` in the interface, `tr("…")` in Rust. The other languages are in `src/lib/i18n/<language>/`:

- `page.json`: the interface
- `engine.json`: messages from the Rust side

To correct a translation, change only the text on the right:

```json
"Ayarlar": "Settings",
```

- Keep placeholders such as `{0}`.
- `{0:one|many}` lists the plural forms. Which ones a language has is in `src/lib/i18n/languages.ts`.
- A `#word` at the end of a key tells apart two meanings of the same Turkish word. It never belongs in the translation.

A new text needs a translation in every language. `pnpm check` tells you what is missing. If you do not speak a language, say so in the pull request.

A new language needs its two dictionaries and an entry in both `src/lib/i18n/languages.ts` and `src-tauri/src/i18n.rs`.

If you do not work with code, use the translation form in the issues.
