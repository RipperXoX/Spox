import { getCurrentWindow } from "@tauri-apps/api/window";
import { collectGarbage, endLowMemory, freeBrowserMemory, isTauriRuntime, trimMemory } from "../ipc/commands";
import { appState } from "../stores/app.svelte";
import { spotifyStore } from "../stores/spotify.svelte";
import { tabsStore } from "../stores/tabs.svelte";

const BACKGROUND_CLEANUP_MS = 20_000;
const LEFT_PAGES_MS = 8_000;

/** Reusable full memory cleanup: prunes inactive JS caches, shrinks SQLite, and trims Win32 working set. */
function runMemoryCleanup() {
  const keepPlaylists = new Set<string>();
  if (tabsStore.activeTab?.kind === "playlist" && tabsStore.activeTab.playlistId) {
    keepPlaylists.add(tabsStore.activeTab.playlistId);
  }
  if (tabsStore.splitTab?.kind === "playlist" && tabsStore.splitTab.playlistId) {
    keepPlaylists.add(tabsStore.splitTab.playlistId);
  }
  const keepSearch =
    tabsStore.activeTab?.kind === "search" || tabsStore.splitTab?.kind === "search";
  spotifyStore.pruneInactiveMemory(keepPlaylists, keepSearch);
  collectGarbage();
  // The DRM player runs inside the browser, so it is left alone while it plays.
  if (!spotifyStore.isWebSdkPlaying) {
    void trimMemory();
    freeBrowserMemory();
  }
  appState.markMemoryCleaned();
}

/** Gives memory back while nobody looks at Spox. */
export function followMemory(isFullscreen: () => boolean) {
  // When entering F11 mode, the background app shell is hidden (display: none); trim unused RAM shortly after.
  $effect(() => {
    if (!isFullscreen()) return;
    const t = setTimeout(() => {
      runMemoryCleanup();
    }, 500);
    return () => clearTimeout(t);
  });

  $effect(() => {
    if (!appState.ecoMode || !appState.ecoTrimMemory) return;
    const t = setTimeout(() => runMemoryCleanup(), 350);
    return () => clearTimeout(t);
  });

  // A window nobody sees needs little memory. The DRM player is left alone while it plays.
  function onWindowHidden(hidden: boolean) {
    if (!hidden) {
      endLowMemory();
      return;
    }
    if (appState.ecoTrimMemory) runMemoryCleanup();
    if (!spotifyStore.isWebSdkPlaying) freeBrowserMemory(true);
  }

  $effect(() => {
    const onVisibility = () => onWindowHidden(document.hidden);
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  });

  // On Windows the page stays "visible" while its window is minimized, so the window is asked.
  $effect(() => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    let minimized = false;
    const unlisten = win.onResized(async () => {
      const now = await win.isMinimized().catch(() => minimized);
      if (now === minimized) return;
      minimized = now;
      onWindowHidden(now);
    });
    return () => void unlisten.then((stop) => stop()).catch(() => {});
  });

  // Most of the time Spox plays behind other windows. What it holds then for quick drawing can go:
  // measured, 145 MB become about 50, and coming back is not slower.
  $effect(() => {
    if (!isTauriRuntime() || appState.autoMemoryCleanMinutes <= 0) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const unlisten = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      clearTimeout(timer);
      if (!focused) timer = setTimeout(runMemoryCleanup, BACKGROUND_CLEANUP_MS);
    });
    return () => {
      clearTimeout(timer);
      void unlisten.then((stop) => stop()).catch(() => {});
    };
  });

  // Once the user stays on a page, the ones before it are thrown away.
  $effect(() => {
    void tabsStore.activeTab?.id;
    const timer = setTimeout(collectGarbage, LEFT_PAGES_MS);
    return () => clearTimeout(timer);
  });

  // General automatic periodic memory cleanup (runs silently in background; even faster in Eco Mode).
  $effect(() => {
    const baseMins = appState.autoMemoryCleanMinutes;
    if (baseMins <= 0) return;
    const effectiveMins = appState.ecoMode ? Math.min(baseMins, 3) : baseMins;
    const intervalMs = effectiveMins * 60_000;
    const id = setInterval(() => {
      runMemoryCleanup();
    }, intervalMs);
    return () => clearInterval(id);
  });
}
