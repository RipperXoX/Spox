<script lang="ts">
  import { untrack } from "svelte";
  import { slide } from "svelte/transition";
  import { t } from "../i18n";
  import { getLyrics, type LyricLine } from "../ipc/commands";
  import { lyricShift } from "../lyricShift.svelte";
  import { followLines } from "../sungLine.svelte";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import SungLine from "./SungLine.svelte";

  /** Three lines of the song that plays: the sung one, the one before and the one that comes from afar.
      Without lyrics that run along there is nothing here. */

  /// Below this height of the page there is room for the sung line alone.
  const ONE_LINE_BELOW = 215;
  const rowPx = $derived(look.pageIsLow ? 34 : 44);
  const alone = $derived(look.pageIsLow && look.pageHeight < ONE_LINE_BELOW);

  const playback = $derived(spotifyStore.playback);
  const track = $derived(playback?.track ?? null);
  const uri = $derived(track?.uri ?? null);
  const off = $derived(appState.ecoMode && appState.ecoMinimalPanels);

  let found = $state.raw<{ uri: string; lines: LyricLine[] } | null>(null);

  $effect(() => {
    if (!uri || off) {
      found = null;
      return;
    }
    const song = untrack(() => track);
    if (!song) return;
    let gone = false;
    getLyrics({
      trackId: song.id,
      trackName: song.name,
      artistName: song.artists[0] ?? "",
      albumName: song.albumName,
      durationMs: song.durationMs,
    })
      .then((lyrics) => lyrics.synced)
      .catch(() => [])
      .then((lines) => {
        if (!gone) found = { uri: song.uri, lines };
      });
    return () => (gone = true);
  });

  /// The room stays while the lyrics of the next song are looked for, so the page does not jump.
  const lines = $derived(found && found.uri === uri ? found.lines : []);
  const open = $derived(Boolean(found && (found.uri !== uri || found.lines.length > 0)));

  const progressMs = $derived((playback?.progressMs ?? 0) + lyricShift(uri ?? undefined));
  const playing = $derived(Boolean(playback?.isPlaying));
  const sung = followLines(() => ({ lines, progressMs, playing }));

  /// One more on each side, which is where the lines come from and go to.
  const near = $derived(
    lines
      .map((line, index) => ({ line, index, step: index - sung.index }))
      .slice(Math.max(0, sung.index - 2), sung.index + 3)
  );
</script>

{#if open}
  <section transition:slide={{ duration: look.still ? 0 : 320 }}>
    <button
      type="button"
      onclick={() => look.show("lyrics")}
      class="relative block w-full overflow-hidden rounded-2xl outline-none focus-visible:ring-2 focus-visible:ring-accent"
      style="height: {rowPx * (alone ? 1 : 3)}px;"
      title={t("Sözleri Aç")}
      aria-label={t("Sözleri Aç")}
    >
      {#key found?.uri}
        {#each near as { line, index, step } (index)}
          <span
            dir="auto"
            aria-hidden={step !== 0}
            class="spox-home-lyric"
            style:--row="{rowPx}px"
            style:top={alone ? "0" : null}
            style:--step={step}
            data-step={step}
          >
            <SungLine {line} active={step === 0} {progressMs} {playing} nextMs={lines[index + 1]?.timeMs} />
          </span>
        {/each}
      {/key}
    </button>
  </section>
{/if}
