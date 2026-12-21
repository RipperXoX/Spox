<script lang="ts">
  import { untrack } from "svelte";
  import { cachedCoverUrl, getLyrics, type LyricsResult } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    open: boolean;
    onClose: () => void;
  }

  let { open, onClose }: Props = $props();

  let lyrics = $state<LyricsResult | null>(null);
  let lastTrackUri = $state<string | null>(null);
  let lineEls = $state<(HTMLButtonElement | null)[]>([]);
  let isSeeking = $state(false);
  let seekDraftMs = $state(0);

  const track = $derived(spotifyStore.playback?.track ?? null);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const progressMs = $derived(isSeeking ? seekDraftMs : (spotifyStore.playback?.progressMs ?? 0));
  const durationMs = $derived(track?.durationMs ?? 0);
  const liked = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);

  const bgStyle = $derived.by(() => {
    if (appState.ecoMode || !appState.coverTint) {
      return "";
    }
    const { r, g, b } = appState.coverTint;
    return `background-image: radial-gradient(circle at 24% 38%, rgba(${r}, ${g}, ${b}, 0.24) 0%, rgba(13, 14, 17, 0) 64%);`;
  });

  const activeLineIndex = $derived.by(() => {
    if (!lyrics || lyrics.synced.length === 0) return -1;
    let idx = -1;
    for (let i = 0; i < lyrics.synced.length; i++) {
      if (lyrics.synced[i].timeMs <= progressMs + 180) idx = i;
      else break;
    }
    return idx;
  });

  $effect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  $effect(() => {
    if (!open || !track) return;
    const uri = track.uri;
    untrack(() => {
      if (uri === lastTrackUri) return;
      lastTrackUri = uri;
      lyrics = null;
      if (appState.ecoMode && appState.ecoMinimalPanels) return;
      void getLyrics({
        trackId: track.id,
        trackName: track.name,
        artistName: track.artists[0] ?? "",
        albumName: track.albumName,
        durationMs: track.durationMs,
      })
        .then((res) => {
          if (lastTrackUri === uri) lyrics = res;
        })
        .catch(() => {});
    });
  });

  $effect(() => {
    if (!open || appState.ecoMode) return;
    const idx = activeLineIndex;
    if (idx >= 0 && lineEls[idx]) {
      lineEls[idx]?.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  });

  function formatTime(ms: number): string {
    const total = Math.max(0, Math.floor(ms / 1000));
    const min = Math.floor(total / 60);
    const sec = total % 60;
    return `${min}:${sec.toString().padStart(2, "0")}`;
  }
</script>

{#if open}
  <div
    class="fixed inset-0 z-[70] flex flex-col justify-between bg-[#0d0e11] p-8 text-[#eceef2] sm:p-12"
    style={bgStyle}
    role="dialog"
    aria-modal="true"
    aria-label="Tam Ekran Oynatıcı"
  >
    <!-- Top bar (draggable window region so user can move Spox freely in F11 mode) -->
    <div
      data-tauri-drag-region
      class="flex cursor-grab items-center justify-between select-none active:cursor-grabbing"
    >
      <div
        data-tauri-drag-region
        class="flex items-center gap-2.5 text-xs font-medium tracking-wider text-[#989da8] uppercase"
      >
        <span class="h-2 w-2 rounded-full bg-[#38d9e8]"></span>
        <span data-tauri-drag-region>Spox • Şimdi Çalıyor</span>
      </div>
      <button
        type="button"
        onclick={onClose}
        class="inline-flex cursor-pointer items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.12] hover:text-white"
        title="Tam ekrandan çık (Esc)"
      >
        <Icon name="close" size={14} />
        <span>Kapat (Esc)</span>
      </button>
    </div>

    <!-- Center Stage -->
    <div class="mx-auto grid w-full max-w-5xl min-h-0 flex-1 grid-cols-1 items-center gap-10 py-8 md:grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)]">
      <!-- Left: Big Cover + Track Info -->
      <div class="flex flex-col items-center text-center md:items-start md:text-left">
        {#if track?.albumImageUrl}
          <img
            src={cachedCoverUrl(track.albumImageUrl)}
            alt={track.albumName}
            class="h-64 w-64 rounded-3xl object-cover shadow-[0_24px_64px_rgba(0,0,0,0.65)] ring-1 ring-white/[0.1] sm:h-76 sm:w-76"
          />
        {:else}
          <div class="flex h-64 w-64 items-center justify-center rounded-3xl bg-white/[0.05] text-[#6d727e] sm:h-76 sm:w-76">
            <Icon name="music" size={48} />
          </div>
        {/if}

        <div class="mt-6 flex w-full max-w-md items-start justify-between gap-3">
          <div class="min-w-0">
            <h1 class="truncate text-2xl font-bold tracking-tight text-white sm:text-3xl">
              {track?.name ?? "Çalan parça yok"}
            </h1>
            <p class="mt-1 truncate text-sm text-[#a5aab5]">
              {track ? track.artists.join(", ") : "Bir parça seçin"}
            </p>
            {#if track?.albumName}
              <p class="mt-0.5 truncate text-xs text-[#757a86]">{track.albumName}</p>
            {/if}
          </div>
          {#if track}
            <button
              type="button"
              onclick={() => void spotifyStore.toggleLikeTrack(track)}
              class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-white/[0.06] transition-colors hover:bg-white/[0.12] {liked
                ? 'text-[#2ec26b]'
                : 'text-[#989da8] hover:text-white'}"
              title={liked ? "Beğenilenlerden çıkar" : "Beğen"}
              aria-label="Beğen"
            >
              <Icon name={liked ? "heart-filled" : "heart"} size={18} />
            </button>
          {/if}
        </div>
      </div>

      <!-- Right: Synced Lyrics (or Recent/Queue fallback) -->
      <div class="no-scrollbar hidden max-h-[58vh] flex-col overflow-y-auto pr-2 md:flex">
        {#if lyrics && lyrics.synced.length > 0}
          <div class="space-y-3.5 py-12">
            {#each lyrics.synced as line, i (line.timeMs + ":" + i)}
              <button
                bind:this={lineEls[i]}
                type="button"
                onclick={() => void spotifyStore.seekTo(line.timeMs)}
                class="block w-full text-left text-xl leading-snug font-semibold transition-all duration-200 {i === activeLineIndex
                  ? 'scale-[1.01] text-white'
                  : i < activeLineIndex
                    ? 'text-white/35 hover:text-white/65'
                    : 'text-white/50 hover:text-white/80'}"
              >
                {line.text || "♪"}
              </button>
            {/each}
          </div>
        {:else if lyrics?.plain}
          <div class="whitespace-pre-line text-base leading-relaxed text-white/75">
            {lyrics.plain}
          </div>
        {:else}
          <div class="my-auto text-center text-sm text-[#787d89]">
            {appState.ecoMode && appState.ecoMinimalPanels
              ? "Sade Eco Modunda şarkı sözleri duraklatıldı."
              : "Bu parça için senkronize şarkı sözü bulunamadı."}
          </div>
        {/if}
      </div>
    </div>

    <!-- Bottom Controls -->
    <div class="mx-auto w-full max-w-3xl space-y-3">
      <div class="flex items-center gap-3 text-xs tabular-nums text-[#989da8]">
        <span class="w-10 text-right">{formatTime(progressMs)}</span>
        <input
          type="range"
          min="0"
          max={Math.max(1, durationMs)}
          value={progressMs}
          oninput={(e) => {
            isSeeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          onchange={(e) => {
            const target = Number((e.currentTarget as HTMLInputElement).value);
            isSeeking = false;
            void spotifyStore.seekTo(target);
          }}
          style="--progress: {durationMs > 0 ? Math.min(100, (progressMs / durationMs) * 100) : 0}%;"
          class="spox-slider flex-1"
          aria-label="Parça konumu"
        />
        <span class="w-10">{formatTime(durationMs)}</span>
      </div>

      <div class="flex items-center justify-center gap-4">
        <button
          type="button"
          onclick={() => spotifyStore.toggleShuffle()}
          class="flex h-10 w-10 items-center justify-center rounded-full transition-colors hover:bg-white/[0.08] {spotifyStore.shuffle
            ? 'text-[#38d9e8]'
            : 'text-[#989da8] hover:text-white'}"
          title="Karıştır"
          aria-label="Karıştır"
        >
          <Icon name="shuffle" size={16} />
        </button>
        <button
          type="button"
          onclick={() => spotifyStore.previous()}
          class="flex h-10 w-10 items-center justify-center rounded-full text-[#d0d4dc] transition-colors hover:bg-white/[0.08] hover:text-white"
          title="Önceki"
          aria-label="Önceki"
        >
          <Icon name="prev" size={18} />
        </button>
        <button
          type="button"
          onclick={() => spotifyStore.togglePlayPause()}
          class="flex h-12 w-12 items-center justify-center rounded-full bg-white text-[#111214] shadow-lg transition-transform hover:scale-105 active:scale-95"
          title="Oynat / Duraklat"
          aria-label="Oynat / Duraklat"
        >
          <Icon name={playing ? "pause" : "play"} size={18} />
        </button>
        <button
          type="button"
          onclick={() => spotifyStore.next()}
          class="flex h-10 w-10 items-center justify-center rounded-full text-[#d0d4dc] transition-colors hover:bg-white/[0.08] hover:text-white"
          title="Sonraki"
          aria-label="Sonraki"
        >
          <Icon name="next" size={18} />
        </button>
        <button
          type="button"
          onclick={() => spotifyStore.cycleRepeat()}
          class="flex h-10 w-10 items-center justify-center rounded-full transition-colors hover:bg-white/[0.08] {spotifyStore.repeatMode !== 'off'
            ? 'text-[#38d9e8]'
            : 'text-[#989da8] hover:text-white'}"
          title="Tekrar"
          aria-label="Tekrar"
        >
          <Icon name="repeat" size={16} />
        </button>
      </div>
    </div>
  </div>
{/if}
