import type { TrackItem } from "./ipc/commands";

/** What a right click can be on. */
export type MenuTarget =
  | { kind: "track"; track: TrackItem }
  | { kind: "artist" | "album" | "user"; uri: string; name: string }
  | { kind: "playlist"; id: string; uri: string; name: string; ownerName?: string; imageUrl?: string | null };

interface MenuOptions {
  /** Plays a song with the list it is in. Without it only the song plays. */
  play?: () => void;
  /** Called when the menu opened another page. */
  onLeave?: () => void;
  /** Takes the item out of the list it is shown in. */
  remove?: { label: string; run: () => void };
}

/** The menu of a song, an artist, an album, a playlist or a person. `ItemMenu.svelte` draws it. */
class ItemMenuState {
  open = $state.raw<(MenuOptions & { target: MenuTarget; x: number; y: number }) | null>(null);

  show(e: MouseEvent, target: MenuTarget, options: MenuOptions = {}) {
    e.preventDefault();
    e.stopPropagation();
    this.open = { ...options, target, x: e.clientX, y: e.clientY };
  }

  close() {
    this.open = null;
  }
}

export const itemMenu = new ItemMenuState();

/** The browser's own menu can reload or print the page. It is only of use for text. */
export function hideBrowserMenu() {
  window.addEventListener("contextmenu", (e) => {
    const onText = (e.target as Element | null)?.closest?.("input, textarea, [contenteditable]");
    if (!onText && !getSelection()?.toString()) e.preventDefault();
  });
}
