<script lang="ts">
  import { getLyrics, type LyricsResult } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { appState } from "../stores/app.svelte";
  import Icon from "./Icon.svelte";

  let loading = $state(false);
  let lyrics = $state<LyricsResult | null>(null);
  let lastTrackUri = $state<string | null>(null);
  let errorText = $state<string | null>(null);
  let lineEls = $state<(HTMLButtonElement | null)[]>([]);
  let lyricsSeq = 0;

  const track = $derived(spotifyStore.playback?.track ?? null);
  const progressMs = $derived(spotifyStore.playback?.progressMs ?? 0);

  const activeLineIndex = $derived.by(() => {
    if (!lyrics || lyrics.synced.length === 0) return -1;
    let idx = -1;
    for (let i = 0; i < lyrics.synced.length; i++) {
      if (lyrics.synced[i].timeMs <= progressMs + 180) {
        idx = i;
      } else {
        break;
      }
    }
    return idx;
  });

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
          errorText = String(err);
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
      el.scrollIntoView({ behavior: appState.ecoMode ? "auto" : "smooth", block: "center" });
    }
  });
</script>

{#if !track}
  <div class="flex flex-1 flex-col items-center justify-center gap-2.5 px-4 text-center">
    <div class="flex h-10 w-10 items-center justify-center rounded-xl bg-white/[0.04] text-[#6d727e]">
      <Icon name="music" size={18} />
    </div>
    <p class="text-xs leading-relaxed text-[#7c818d]">
      Bir parça çaldığında senkronize şarkı sözleri burada otomatik görünür.
    </p>
  </div>
{:else if loading}
  <div class="flex flex-1 items-center justify-center text-xs text-[#757a86]">
    Şarkı sözleri yükleniyor...
  </div>
{:else if errorText}
  <div class="rounded-xl bg-white/[0.03] p-3 text-xs text-[#8e939f]">
    Sözler alınamadı: {errorText}
  </div>
{:else if !lyrics || !lyrics.found}
  <div class="flex flex-1 flex-col items-center justify-center px-4 text-center text-xs text-[#7c818d]">
    <div class="font-medium text-[#c5c9d2]">{track.name}</div>
    <p class="mt-1">Bu parça için LRCLIB kaydı bulunamadı.</p>
  </div>
{:else if lyrics.instrumental}
  <div class="flex flex-1 flex-col items-center justify-center px-4 text-center text-xs text-[#878c98]">
    <div class="font-medium text-[#eceef2]">{track.name}</div>
    <p class="mt-1.5">Enstrümantal parça</p>
  </div>
{:else if lyrics.synced.length > 0}
  <div class="spox-page-scroll flex-1 space-y-2 overflow-y-auto">
    {#each lyrics.synced as line, idx (line.timeMs + ":" + idx)}
      {@const isCurrent = idx === activeLineIndex}
      {@const isPast = idx < activeLineIndex}
      <button
        type="button"
        bind:this={lineEls[idx]}
        onclick={() => spotifyStore.seekTo(line.timeMs)}
        class="block w-full rounded-lg px-2 py-1 text-left text-[13.5px] leading-relaxed transition-colors hover:bg-white/[0.04] {isCurrent
          ? 'font-medium text-[#eceef2]'
          : isPast
            ? 'text-[#6c717d]'
            : 'text-[#9297a3]'}"
      >
        {line.text || "···"}
      </button>
    {/each}
  </div>
{:else if lyrics.plain}
  <div class="spox-page-scroll flex-1 overflow-y-auto whitespace-pre-line text-[13px] leading-relaxed text-[#9fa4b0]">
    {lyrics.plain}
  </div>
{/if}
