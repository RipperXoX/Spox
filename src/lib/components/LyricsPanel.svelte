<script lang="ts">
  import { errorMessage } from "../errorMessage";
  import { t } from "../i18n";
  import { getLyrics, type LyricsResult } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { sight } from "../sight.svelte";
  import { appState } from "../stores/app.svelte";
  import Icon from "./Icon.svelte";
  import SungLine from "./SungLine.svelte";
  import { followLines } from "../sungLine.svelte";

  let loading = $state(false);
  let lyrics = $state<LyricsResult | null>(null);
  let lastTrackUri = $state<string | null>(null);
  let errorText = $state<string | null>(null);
  let lineEls = $state<(HTMLButtonElement | null)[]>([]);
  let lyricsSeq = 0;

  const track = $derived(spotifyStore.playback?.track ?? null);
  const progressMs = $derived(spotifyStore.playback?.progressMs ?? 0);

  const sung = followLines(() => ({
    lines: lyrics?.synced,
    progressMs: progressMs,
    playing: Boolean(spotifyStore.playback?.isPlaying),
  }));
  const activeLineIndex = $derived(sung.index);

  $effect(() => {
    const current = track;
    if (!current) {
      lyricsSeq += 1;
      lastTrackUri = null;
      lyrics = null;
      errorText = null;
      loading = false;
      return;
    }
    if (current.uri === lastTrackUri) return;
    lastTrackUri = current.uri;
    const seq = ++lyricsSeq;
    loading = true;
    errorText = null;

    void getLyrics({
      trackId: current.id,
      trackName: current.name,
      artistName: current.artists[0] ?? "",
      albumName: current.albumName,
      durationMs: current.durationMs,
    })
      .then((res) => {
        if (seq === lyricsSeq) {
          lyrics = res;
        }
      })
      .catch((err) => {
        if (seq === lyricsSeq) {
          errorText = errorMessage(err);
          lyrics = null;
        }
      })
      .finally(() => {
        if (seq === lyricsSeq) {
          loading = false;
        }
      });
  });

  $effect(() => {
    const idx = activeLineIndex;
    if (idx < 0) return;
    const el = lineEls[idx];
    if (el) {
      el.scrollIntoView({ behavior: appState.calm || sight.hidden ? "auto" : "smooth", block: "center" });
    }
  });
</script>

{#if !track}
  <div class="flex flex-1 flex-col items-center justify-center gap-2.5 px-4 text-center">
    <div class="flex h-10 w-10 items-center justify-center rounded-xl bg-white/[0.04] text-faint">
      <Icon name="music" size={18} />
    </div>
    <p class="text-xs leading-relaxed text-muted">
      {t("Bir parça çaldığında senkronize şarkı sözleri burada otomatik görünür.")}
    </p>
  </div>
{:else if loading}
  <div class="flex flex-1 items-center justify-center text-xs text-muted">
    {t("Şarkı sözleri yükleniyor...")}
  </div>
{:else if errorText}
  <div class="rounded-xl bg-white/[0.03] p-3 text-xs text-mid">
    {t("Sözler alınamadı: {0}", errorText)}
  </div>
{:else if !lyrics || !lyrics.found}
  <div class="flex flex-1 flex-col items-center justify-center px-4 text-center text-xs text-muted">
    <div class="font-medium text-dim">{track.name}</div>
    <p class="mt-1">{t("Bu parça için LRCLIB kaydı bulunamadı.")}</p>
  </div>
{:else if lyrics.instrumental}
  <div class="flex flex-1 flex-col items-center justify-center px-4 text-center text-xs text-mid">
    <div class="font-medium text-ink">{track.name}</div>
    <p class="mt-1.5">{t("Enstrümantal parça")}</p>
  </div>
{:else if lyrics.synced.length > 0}
  <div class="spox-page-scroll flex-1 space-y-1 overflow-y-auto">
    {#each lyrics.synced as line, idx (line.timeMs + ":" + idx)}
      {@const isCurrent = idx === activeLineIndex}
      {@const isPast = idx < activeLineIndex}
      <button
        type="button"
        bind:this={lineEls[idx]}
        onclick={() => spotifyStore.seekTo(line.timeMs)}
        dir="auto"
        class="block w-full rounded-lg px-2 py-1 text-start text-[13.5px] leading-snug transition-colors hover:bg-white/[0.04] {isCurrent
          ? 'font-medium text-ink'
          : isPast
            ? 'text-faint'
            : 'text-mid'}"
      >
        <SungLine
          {line}
          active={isCurrent}
          {progressMs}
          playing={Boolean(spotifyStore.playback?.isPlaying)}
          nextMs={lyrics.synced[idx + 1]?.timeMs}
        />
      </button>
    {/each}
  </div>
{:else if lyrics.plain}
  <div class="spox-page-scroll flex-1 overflow-y-auto whitespace-pre-line text-[13px] leading-relaxed text-mid">
    {lyrics.plain}
  </div>
{/if}
