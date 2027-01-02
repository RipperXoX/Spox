import { untrack } from "svelte";
import {
  extractCoverTint,
  setFadeSeconds,
  setWebSdkState,
  syncOsMedia,
} from "../ipc/commands";
import { sight } from "../sight.svelte";
import { appState } from "../stores/app.svelte";
import { sleepTimer } from "../stores/sleepTimer.svelte";
import { privateSession } from "../stores/privateSession.svelte";
import { spotifyStore } from "../stores/spotify.svelte";

/** Keeps the song on screen, its colour and the media keys of the system up to date. */
export function followPlayback(isSeeking: () => boolean) {
  // Reads everything that moves the end of the song: a seek, a pause, the next song.
  $effect(() => {
    void sleepTimer.followSong().catch(() => {});
  });

  let lastTintUrl: string | null = null;
  // Extract subtle, soft album tint in Rust when cover changes (skipped in Eco Mode).
  $effect(() => {
    const coverUrl = spotifyStore.playback?.track?.albumImageUrl ?? null;
    if (!coverUrl) {
      lastTintUrl = null;
      appState.coverTint = null;
      return;
    }
    if (appState.ecoMode) return;
    if (coverUrl === lastTintUrl) return;
    lastTintUrl = coverUrl;
    void extractCoverTint(coverUrl).then((tint) => {
      if (lastTintUrl === coverUrl) {
        appState.coverTint = tint;
      }
    });
  });

  // Lightweight local progress ticker: completely sleeps via visibilitychange when hidden (0% CPU).
  $effect(() => {
    const isPlaying = Boolean(spotifyStore.playback?.isPlaying);
    if (!isPlaying) return;
    const stepMs = appState.calm || sight.hidden ? 1000 : 400;
    let lastTick = performance.now();
    let id: ReturnType<typeof setInterval> | null = null;

    const startTicker = () => {
      if (id || document.hidden) return;
      lastTick = performance.now();
      const tick = () => {
        const now = performance.now();
        const delta = Math.max(0, Math.min(2000, Math.round(now - lastTick)));
        lastTick = now;
        if (
          document.hidden ||
          isSeeking() ||
          !spotifyStore.playback?.track ||
          !spotifyStore.playback.isPlaying
        ) {
          return;
        }
        // Counting on alone would drift, and miss all the time that the window was hidden.
        const nextMs = spotifyStore.playerPositionMs ?? spotifyStore.playback.progressMs + delta;
        spotifyStore.playback.progressMs = Math.min(nextMs, spotifyStore.playback.track.durationMs);
      };
      untrack(tick);
      id = setInterval(tick, stepMs);
    };

    const onVis = () => {
      if (document.hidden) {
        if (id) {
          clearInterval(id);
          id = null;
        }
      } else {
        startTicker();
      }
    };

    startTicker();
    document.addEventListener("visibilitychange", onVis);
    return () => {
      if (id) clearInterval(id);
      document.removeEventListener("visibilitychange", onVis);
    };
  });

  // Closing the window hides it while the official DRM player plays in it. Otherwise the whole
  // WebView can go, which frees its memory.
  $effect(() => {
    void setWebSdkState(spotifyStore.isWebSdkLoaded, spotifyStore.isWebSdkPlaying);
  });

  void privateSession.load();
  $effect(() => privateSession.endWithoutEngine());

  $effect(() => {
    void setFadeSeconds(appState.crossfadeSeconds).catch(() => {});
  });

  const mediaTitle = $derived(spotifyStore.playback?.track?.name ?? null);
  const mediaArtist = $derived(
    spotifyStore.playback?.track ? spotifyStore.playback.track.artists.join(", ") : null
  );
  const mediaAlbum = $derived(spotifyStore.playback?.track?.albumName ?? null);
  const mediaCover = $derived(spotifyStore.playback?.track?.albumImageUrl ?? null);
  const mediaDuration = $derived(spotifyStore.playback?.track?.durationMs ?? null);
  const mediaPlaying = $derived(Boolean(spotifyStore.playback?.isPlaying));

  // Sync active track & playback status to Windows SMTC / macOS Now Playing / Linux MPRIS
  // only when primitive metadata or play/pause state actually changes.
  $effect(() => {
    const pos = untrack(() => spotifyStore.playback?.progressMs ?? null);
    void syncOsMedia({
      title: mediaTitle,
      artist: mediaArtist,
      album: mediaAlbum,
      coverUrl: mediaCover,
      positionMs: pos,
      durationMs: mediaDuration,
      isPlaying: mediaPlaying,
    });
  });

  // Eco-aware playback polling: conservative intervals to avoid Spotify API rate limits.
  $effect(() => {
    if (!spotifyStore.isAuthenticated) return;
    const intervalMs = appState.ecoMode ? 45000 : 12000;
    const id = setInterval(() => {
      if (!document.hidden) {
        void spotifyStore.refreshPlayback();
      }
    }, intervalMs);
    return () => clearInterval(id);
  });
}
