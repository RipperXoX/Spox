import { appState } from "../stores/app.svelte";
import { spotifyStore } from "../stores/spotify.svelte";

/** Fades the songs of the official players out and in. Spox's own engine does it by itself. */
export function followCrossfade() {
  let crossfadeActiveForUri: string | null = null;
  let crossfadeRestoreVol: number | null = null;
  let crossfadeEnds = false;
  let crossfadeInUri: string | null = null;
  let crossfadeVolumePick = 0;
  $effect(() => {
    const cfSec = spotifyStore.audioEngineMode === "native" ? 0 : appState.crossfadeSeconds;
    const pb = spotifyStore.playback;
    const tr = pb?.track;
    // A volume the user picks during the fade is the one to keep.
    if (crossfadeRestoreVol !== null && spotifyStore.volumePicks !== crossfadeVolumePick) {
      crossfadeVolumePick = spotifyStore.volumePicks;
      crossfadeRestoreVol = spotifyStore.muted ? 0 : spotifyStore.lastVolume;
    }
    // The song came to its end, so the next one comes up from quiet.
    if (crossfadeRestoreVol !== null && crossfadeEnds && tr && tr.uri !== crossfadeActiveForUri) {
      crossfadeInUri = tr.uri;
      crossfadeActiveForUri = tr.uri;
      crossfadeEnds = false;
    }
    if (crossfadeRestoreVol !== null && crossfadeInUri !== null) {
      const progress = pb?.progressMs ?? 0;
      const wayInMs = cfSec * 1000;
      if (tr?.uri === crossfadeInUri && progress < wayInMs) {
        const vol = Math.round(crossfadeRestoreVol * Math.max(0.08, progress / wayInMs));
        void spotifyStore.changeVolume(vol, { remember: false });
        return;
      }
      crossfadeInUri = null;
      crossfadeActiveForUri = null;
    }
    if (crossfadeRestoreVol !== null && (cfSec <= 0 || tr?.uri !== crossfadeActiveForUri)) {
      const restore = crossfadeRestoreVol;
      crossfadeRestoreVol = null;
      crossfadeActiveForUri = null;
      crossfadeEnds = false;
      void spotifyStore.changeVolume(restore);
    }
    // Only for music that plays here. A song on repeat and a podcast have no next song.
    if (
      cfSec <= 0 ||
      !pb?.isPlaying ||
      !tr ||
      tr.durationMs < cfSec * 1000 + 8000 ||
      !spotifyStore.playsHere ||
      spotifyStore.repeatMode === "track" ||
      tr.uri.startsWith("spotify:episode:")
    ) {
      return;
    }
    const remainingMs = tr.durationMs - pb.progressMs;
    const cfMs = cfSec * 1000;
    if (remainingMs > 0 && remainingMs <= cfMs) {
      if (crossfadeActiveForUri !== tr.uri) {
        crossfadeActiveForUri = tr.uri;
        crossfadeRestoreVol = spotifyStore.muted ? 0 : spotifyStore.lastVolume;
        crossfadeVolumePick = spotifyStore.volumePicks;
      }
      const baseVol = crossfadeRestoreVol ?? spotifyStore.lastVolume;
      const ratio = Math.max(0.08, remainingMs / cfMs);
      const nextVol = Math.round(baseVol * ratio);
      if (baseVol > 0) {
        void spotifyStore.changeVolume(nextVol, { remember: false });
      }
      // The next song follows by itself. Asking for it as well could skip one.
      crossfadeEnds = remainingMs <= 1500;
    } else if (crossfadeRestoreVol !== null && crossfadeActiveForUri === tr.uri && remainingMs > cfMs + 1500) {
      const restore = crossfadeRestoreVol;
      crossfadeRestoreVol = null;
      crossfadeActiveForUri = null;
      void spotifyStore.changeVolume(restore);
    }
  });
}
