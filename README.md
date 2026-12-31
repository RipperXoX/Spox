<div align="center">
  <img src="public/spox-icon.png" alt="Spox logo" width="84" height="84" />
  <h1>Spox</h1>
  <p>
    A light, open-source <strong>Spotify desktop client</strong> for Windows and macOS.<br />
    Low memory, low power, its own audio engine.
  </p>
  <p>
    <a href="https://github.com/RipperXoX/Spox/releases/latest"><img src="https://img.shields.io/github/v/release/RipperXoX/Spox?style=flat-square&color=38d9e8&label=release" alt="Latest release" /></a>
    <a href="https://github.com/RipperXoX/Spox/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/RipperXoX/Spox/ci.yml?branch=main&style=flat-square&label=checks" alt="Checks" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2ec26b?style=flat-square" alt="MIT license" /></a>
    <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Rust-librespot%200.8-dea584?style=flat-square" alt="Rust, librespot 0.8" />
    <img src="https://img.shields.io/badge/Svelte-5-ff3e00?style=flat-square" alt="Svelte 5" />
  </p>
  <p>
    <a href="https://github.com/RipperXoX/Spox/releases/latest"><strong>Download for Windows</strong></a>
    &nbsp;•&nbsp;
    <a href="#macos"><strong>Install on macOS</strong></a>
  </p>
  <p><strong>English</strong> • <a href="README.tr.md">Türkçe</a></p>
  <img src="docs/images/home.webp" alt="The Spox home page, with what friends are listening to on the right" width="900" />
</div>

> [!NOTE]
> Playing music needs **Spotify Premium**. The songs and covers in the pictures are made up.

## Contents

[Features](#features) • [Install](#install) • [Keyboard shortcuts](#keyboard-shortcuts) • [Terminal commands](#terminal-commands) • [Development](#development) • [Contributing](#contributing) • [License](#license)

## Features

### Light

- **Eco Tray Mode** ends the web view when you close the window. Music goes on in the background with about **15–25 MB of RAM** and **less than 0.5% CPU**.
- **Its own audio engine** (librespot) plays without the official Spotify app, at **96, 160 or 320 kbps**, with a **10-band equalizer**.
- A local cache opens pages and covers you have seen before right away.

### Yours

- **Move the parts:** drop the queue, friends, now playing or the lyrics at any edge of each other, or let them float. The sidebar and the player move too, and every border can be pulled.
- **Looks for every part and page**, from covers to a timeline, and five ready-made layouts to start from.
- **14 themes**, dark and light, plus one made from a color of your own, and any accent color. The Desktop theme lets your wallpaper through, Wallpaper Engine included *(Windows)*.
- **13 languages**. Spox picks the language of your computer by itself, and in Arabic the whole interface runs from right to left.
- A **mini player** you can resize freely, from a thin bar to an album card.
- Interface size from 90% to 140%, and shortcuts you can change.

<table>
  <tr>
    <td width="50%"><img src="docs/images/lyrics.webp" alt="Synced lyrics in full screen" /></td>
    <td width="50%"><img src="docs/images/playlist.webp" alt="A playlist in the Purple Night theme" /></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/light.webp" alt="The same playlist in the Lavender theme" /></td>
    <td width="50%"><img src="docs/images/arabic.webp" alt="The interface in Arabic, from right to left" /></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/glass.webp" alt="The For You page in the Glass theme, with the glass player and no sidebar" /></td>
    <td width="50%"><img src="docs/images/desk.webp" alt="The Wide desk layout: player on top, queue and now playing with places of their own" /></td>
  </tr>
</table>

### Listening

- **Synced lyrics** in the side panel and in full screen.
- **Your Spotify mixes**, new releases from your artists, and podcasts.
- **Spox recap:** your week, month and year in music, with a card to share, and smart playlists that keep themselves up to date.
- **Playlist tools:** select and sort many songs at once, folders, automatic backups, and removing songs that are there twice or can no longer be played.

### Together

- **Jam:** listen together through a QR code, a link or Discord.
- **Blend** playlists, and **Listen along** with what a friend is playing.
- **Private session:** friends and Discord do not see what you play.
- **Discord Rich Presence** and **Last.fm**.

### For streamers

- A **song card for OBS** with a transparent background and no plugin: 5 layouts, 8 themes, live lyrics, and a live preview in the settings.
- **Song requests** from Twitch chat and with Kick channel points.

## Install

### Windows

Download the file ending in `x64-setup.exe` from the [latest release](https://github.com/RipperXoX/Spox/releases/latest) and run it. It needs no administrator rights. Spox updates itself after that.

### macOS

macOS 13.3 or later, on Apple Silicon and Intel. Open **Terminal**, paste this line and press Enter:

```bash
curl -fsSL https://raw.githubusercontent.com/RipperXoX/Spox/main/scripts/install-macos.sh | bash
```

It downloads the latest release, checks its SHA-256 checksum against the list in that release and puts Spox into your Applications folder. Run it again to update. You can read it first: [`scripts/install-macos.sh`](scripts/install-macos.sh).

<details>
<summary>Install with the <code>.dmg</code> instead</summary>

1. Download the file ending in `universal.dmg` from the [latest release](https://github.com/RipperXoX/Spox/releases/latest), open it and drag Spox into Applications.
2. Open Spox once. macOS says that it cannot verify the developer and blocks it. Close that window.
3. Go to Apple menu > **System Settings** > **Privacy & Security** and scroll down to **Security**.
4. Click **Open Anyway** next to Spox, enter your Mac password and confirm. The button is there for about an hour after you tried to open the app.

This is needed only the first time. Apple explains it here: [Open apps safely on your Mac](https://support.apple.com/en-us/102445).

</details>

<details>
<summary>Good to know on a Mac</summary>

- Spox is not signed with a paid Apple developer certificate. Installed with the Terminal command, macOS does not show the warning about that, so copy the command only from this page.
- After an update, macOS may ask for your password so that Spox can read its sign-in from the Keychain. Choose **Always Allow**.
- The **Compatible (official DRM)** sound mode is not available on macOS. Music plays with the local engine or, on Apple Silicon, with **Soloist** if you like.

</details>

## Keyboard shortcuts

On a Mac, use `⌘` instead of `Ctrl`, except for global shortcuts. Press `?` in Spox to see all of them.

| Shortcut | What it does |
| :--- | :--- |
| `Space` | Play or pause |
| `Ctrl + K` | Quick commands |
| `Ctrl + \` | Show or hide the right panel |
| `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | Make the interface larger, smaller or reset it |
| `F11` (Mac: `⌘ + Shift + F`) | Full screen player |
| `Ctrl + Alt + M` | Show or hide the mini player *(when global shortcuts are on)* |

## Terminal commands

While Spox is open you can control it from a terminal:

```text
spox play-pause        spox volume 40         spox like
spox next              spox volume +5         spox now-playing
spox previous          spox mute              spox <Spotify link>
```

## Development

You need [Node.js](https://nodejs.org/) 20 or later, [pnpm](https://pnpm.io/) and stable [Rust](https://rustup.rs/). On Windows you also need the Visual Studio C++ Build Tools and WebView2.

```bash
pnpm install
pnpm dev          # only the interface, in a browser
pnpm tauri dev    # the whole app
pnpm check        # types and translations
```

Spox uses librespot 0.8.0 with a few small changes ([`src-tauri/librespot.patch`](src-tauri/librespot.patch)). `pnpm tauri` prepares it by itself. If you run `cargo` directly, run `node scripts/librespot.mjs` once before.

| Folder | What is in it |
| :--- | :--- |
| `src/` | The interface: Svelte 5 and TypeScript |
| `src/lib/i18n/` | The languages |
| `src-tauri/src/audio/` | The audio engine and what comes from Spotify |
| `src-tauri/src/extras/` | OBS, Discord, Last.fm, Twitch, Kick and lyrics |
| `src-tauri/src/system/` | Shortcuts, terminal commands, alarm, sleep timer |

## Contributing

Bug reports, ideas and better translations are welcome: [open an issue](https://github.com/RipperXoX/Spox/issues/new/choose). To send code, read [CONTRIBUTING.md](CONTRIBUTING.md) first. Please report security problems [privately](SECURITY.md).

## License

[MIT](LICENSE). Spox is an independent project. It is not affiliated with or endorsed by Spotify.
