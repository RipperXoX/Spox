import { t } from "./i18n";
import { IS_MAC, MOD_KEY } from "./platform";
import { appState } from "./stores/app.svelte";

interface ShortcutInfo {
  id: string;
  label: string;
  group: string;
  /** The first one is shown. A combo is written like `Ctrl+Shift+M`; `Ctrl` also means ⌘. */
  keys: string[];
  /** Counts only while the full screen player is open, where it goes before the others. */
  fullscreen?: boolean;
  /** Also works while typing or while a dialog is open. */
  always?: boolean;
}

export const SHORTCUTS = [
  { id: "playPause", group: t("Çalma"), label: t("Oynat / duraklat"), keys: ["Space"] },
  { id: "next", group: t("Çalma"), label: t("Sonraki şarkı"), keys: ["Ctrl+ArrowRight"] },
  { id: "previous", group: t("Çalma"), label: t("Önceki şarkı"), keys: ["Ctrl+ArrowLeft"] },
  { id: "seekForward", group: t("Çalma"), label: t("10 saniye ileri sar"), keys: ["Shift+ArrowRight"] },
  { id: "seekBack", group: t("Çalma"), label: t("10 saniye geri sar"), keys: ["Shift+ArrowLeft"] },
  { id: "volumeUp", group: t("Çalma"), label: t("Sesi artır"), keys: ["Ctrl+ArrowUp"] },
  { id: "volumeDown", group: t("Çalma"), label: t("Sesi azalt"), keys: ["Ctrl+ArrowDown"] },
  { id: "mute", group: t("Çalma"), label: t("Sesi kapat / aç"), keys: ["Ctrl+Shift+M"] },
  { id: "shuffle", group: t("Çalma"), label: t("Karıştır"), keys: ["Ctrl+S"] },
  { id: "repeat", group: t("Çalma"), label: t("Tekrarla"), keys: ["Ctrl+Shift+R"] },
  { id: "like", group: t("Çalma"), label: t("Çalan şarkıyı beğen"), keys: ["Ctrl+L"] },

  { id: "search", group: t("Gezinme"), label: t("Arama kutusuna geç"), keys: ["/", "Ctrl+F"] },
  { id: "palette", group: t("Gezinme"), label: t("Hızlı komutlar"), keys: ["Ctrl+K"], always: true },
  { id: "back", group: t("Gezinme"), label: t("Geri"), keys: ["Alt+ArrowLeft"], always: !IS_MAC },
  { id: "forward", group: t("Gezinme"), label: t("İleri"), keys: ["Alt+ArrowRight"], always: !IS_MAC },
  { id: "home", group: t("Gezinme"), label: t("Ana Sayfa"), keys: ["Alt+1"] },
  { id: "library", group: t("Gezinme"), label: t("Kitaplığın"), keys: ["Alt+2"] },
  { id: "liked", group: t("Gezinme"), label: t("Beğenilenler"), keys: ["Alt+3"] },
  { id: "downloads", group: t("Gezinme"), label: t("İndirilenler"), keys: ["Alt+4"] },
  { id: "activity", group: t("Gezinme"), label: t("Etkinlik"), keys: ["Alt+5"] },
  { id: "podcasts", group: t("Gezinme"), label: t("Podcastler"), keys: ["Alt+6"] },
  { id: "settings", group: t("Gezinme"), label: t("Ayarlar"), keys: ["Ctrl+,"] },
  { id: "closeTab", group: t("Gezinme"), label: t("Açık sayfayı kapat"), keys: ["Ctrl+W"] },
  { id: "shortcuts", group: t("Gezinme"), label: t("Kısayolları göster"), keys: ["?"] },

  {
    id: "fullscreen",
    group: t("Görünüm"),
    label: t("Tam ekran oynatıcı"),
    // macOS keeps F11 for itself ("Show Desktop").
    keys: IS_MAC ? ["Ctrl+Shift+F", "F11"] : ["F11"],
    always: true,
  },
  { id: "mini", group: t("Görünüm"), label: t("Mini oynatıcı"), keys: ["Ctrl+M"] },
  { id: "lyrics", group: t("Görünüm"), label: t("Şarkı sözleri"), keys: ["Ctrl+Shift+L"] },
  { id: "panel", group: t("Görünüm"), label: t("Sağ panel"), keys: ["Ctrl+J", "Ctrl+\\"], always: true },
  { id: "zoomIn", group: t("Görünüm"), label: t("Arayüzü büyüt"), keys: ["Ctrl+Plus", "Ctrl+="], always: true },
  { id: "zoomOut", group: t("Görünüm"), label: t("Arayüzü küçült"), keys: ["Ctrl+-"], always: true },
  { id: "zoomReset", group: t("Görünüm"), label: t("Arayüz boyutunu sıfırla"), keys: ["Ctrl+0"], always: true },

  { id: "fsLyrics", group: t("Tam ekrandayken"), label: t("Sözleri göster / gizle"), keys: ["L"], fullscreen: true },
  { id: "fsCover", group: t("Tam ekrandayken"), label: t("Kapağı göster / gizle"), keys: ["C"], fullscreen: true },
  { id: "fsBackground", group: t("Tam ekrandayken"), label: t("Arka planı değiştir"), keys: ["B"], fullscreen: true },
  { id: "fsForward", group: t("Tam ekrandayken"), label: t("5 saniye ileri sar"), keys: ["ArrowRight"], fullscreen: true },
  { id: "fsBack", group: t("Tam ekrandayken"), label: t("5 saniye geri sar"), keys: ["ArrowLeft"], fullscreen: true },
] as const satisfies readonly ShortcutInfo[];

export type ShortcutId = (typeof SHORTCUTS)[number]["id"];

const ALL: readonly ShortcutInfo[] = SHORTCUTS;
const MODIFIERS = ["Control", "Meta", "Alt", "AltGraph", "Shift"];

/** Those of the text fields, the dialogs and the keyboard navigation. */
const RESERVED = new Set([
  "Escape", "Tab", "Shift+Tab", "Enter", "Backspace", "Delete",
  "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+A", "Ctrl+Z", "Ctrl+Y",
]);

function modifiersOf(e: KeyboardEvent): string[] {
  return [
    ...(e.ctrlKey || e.metaKey ? ["Ctrl"] : []),
    ...(e.altKey ? ["Alt"] : []),
    ...(e.shiftKey ? ["Shift"] : []),
  ];
}

/** What was pressed, or null while only Ctrl, Alt or Shift is down. */
export function comboOf(e: KeyboardEvent): string | null {
  if (MODIFIERS.includes(e.key) || e.key === "Dead" || e.key === "Process") return null;
  // The Windows key belongs to Windows.
  if (e.metaKey && !IS_MAC) return null;
  const modifiers = modifiersOf(e);
  if (e.code === "Space") return [...modifiers, "Space"].join("+");
  // With Alt many layouts type another sign, so the place of the key counts.
  const onKeyboard = e.altKey ? e.code.match(/^(?:Key|Digit)(.)$/)?.[1] : undefined;
  if (onKeyboard) return [...modifiers, onKeyboard].join("+");
  if (e.key.length > 1) return [...modifiers, e.key].join("+");
  if (/[\p{L}\d]/u.test(e.key)) return [...modifiers, e.key.toUpperCase()].join("+");
  // A sign says already whether Shift was needed for it, and that differs from layout to layout.
  return [...modifiers.filter((m) => m !== "Shift"), e.key === "+" ? "Plus" : e.key].join("+");
}

/**
 * The same for a shortcut that works everywhere. Windows and macOS want the place of the key, and
 * a plain key would be taken away from every other program.
 */
export function globalComboOf(e: KeyboardEvent): string | null {
  if (MODIFIERS.includes(e.key) || (e.metaKey && !IS_MAC)) return null;
  const key = e.code.replace(/^(?:Key|Digit|Arrow)/, "");
  const modifiers = [
    ...(e.ctrlKey ? ["Ctrl"] : []),
    ...(e.metaKey ? ["Cmd"] : []),
    ...(e.altKey ? ["Alt"] : []),
    ...(e.shiftKey ? ["Shift"] : []),
  ];
  return [...modifiers, key].join("+");
}

/** Why this combo cannot be used, or null. */
export function comboProblem(combo: string, everywhere: boolean): string | null {
  if (everywhere) {
    if (/^(Ctrl|Cmd|Alt)\+/.test(combo) || /^(Shift\+)?(F\d+|Media\w+)$/.test(combo)) return null;
    return t("Her yerde çalışması için Ctrl ya da Alt ile birlikte bas.");
  }
  return RESERVED.has(combo) ? t("Bu tuş yazı yazarken ya da pencereleri kapatırken gerekiyor.") : null;
}

const KEY_NAMES: Record<string, string> = {
  Ctrl: MOD_KEY,
  Cmd: "⌘",
  Alt: IS_MAC ? "⌥" : "Alt",
  Space: t("Boşluk"),
  Plus: "+",
  ArrowLeft: "←",
  ArrowRight: "→",
  ArrowUp: "↑",
  ArrowDown: "↓",
  Left: "←",
  Right: "→",
  Up: "↑",
  Down: "↓",
  MediaPlayPause: t("Medya: Oynat"),
  MediaTrackNext: t("Medya: Sonraki"),
  MediaTrackPrevious: t("Medya: Önceki"),
};

/** One text for each key of the combo. */
export function keyCaps(combo: string): string[] {
  return combo ? combo.split("+").map((key) => KEY_NAMES[key] ?? key) : [];
}

export function keysOf(id: ShortcutId): readonly string[] {
  const own = appState.shortcutKeys[id];
  if (own !== undefined) return own ? [own] : [];
  const { keys } = ALL.find((s) => s.id === id)!;
  // A key the user gave to something else is no longer one of these.
  const taken = Object.entries(appState.shortcutKeys)
    .filter(([other]) => isForFullscreen(other) === isForFullscreen(id))
    .map(([, key]) => key);
  return keys.filter((key) => !taken.includes(key));
}

function isForFullscreen(id: string): boolean {
  return Boolean(ALL.find((s) => s.id === id)?.fullscreen);
}

/** Gives the combo to this shortcut and takes it from the one that had it. */
export function saveShortcut(id: ShortcutId, combo: string) {
  const other = combo ? shortcutUsing(combo, id) : null;
  if (other) appState.setShortcut(other, keysOf(other).find((key) => key !== combo) ?? "");
  appState.setShortcut(id, combo);
}

/** Back to the keys it had at first, also when they are used for something else by now. */
export function resetShortcut(id: ShortcutId) {
  const { keys } = ALL.find((s) => s.id === id)!;
  for (const key of keys) {
    const other = shortcutUsing(key, id);
    if (other) appState.setShortcut(other, undefined);
  }
  appState.setShortcut(id, undefined);
}

/** For the hint of a button, for example `Karıştır (Ctrl+S)`. */
export function withKeys(text: string, id: ShortcutId): string {
  const combo = keysOf(id)[0];
  return combo ? `${text} (${keyCaps(combo).join("+")})` : text;
}

/** What already uses this combo in the same place. */
export function shortcutUsing(combo: string, except: ShortcutId): ShortcutId | null {
  return (
    SHORTCUTS.find(
      (s) =>
        s.id !== except &&
        isForFullscreen(s.id) === isForFullscreen(except) &&
        keysOf(s.id).includes(combo)
    )?.id ?? null
  );
}

/** The shortcut to run for this key press. */
export function shortcutFor(
  e: KeyboardEvent,
  where: { fullscreen: boolean; busy: boolean }
): ShortcutId | null {
  const combo = comboOf(e);
  if (!combo) return null;
  const matches = ALL.filter((s) => keysOf(s.id as ShortcutId).includes(combo));
  const found = (where.fullscreen && matches.find((s) => s.fullscreen)) || matches.find((s) => !s.fullscreen);
  if (!found || (where.busy && !(found.always && /^(Ctrl|Alt|F\d)/.test(combo)))) return null;
  return found.id as ShortcutId;
}
