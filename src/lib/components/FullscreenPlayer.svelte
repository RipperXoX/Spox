<script lang="ts">
  import { untrack } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { cachedCoverUrl, getLyrics, isTauriRuntime, type LyricsResult } from "../ipc/commands";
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
  let showLyrics = $state(true);
  let chromeIdle = $state(false);
  let lastScrolledIdx = -1;

  const track = $derived(spotifyStore.playback?.track ?? null);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const progressMs = $derived(isSeeking ? seekDraftMs : (spotifyStore.playback?.progressMs ?? 0));
  const durationMs = $derived(track?.durationMs ?? 0);
  const liked = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);
  const lyricsEnabled = $derived(showLyrics && !(appState.ecoMode && appState.ecoMinimalPanels));

  const bgStyle = $derived.by(() => {
    if (appState.ecoMode || !appState.ambientTintEnabled || !appState.coverTint) {
      return "";
    }
    const { r, g, b } = appState.coverTint;
    return `background-image: radial-gradient(circle at 24% 38%, rgba(${r}, ${g}, ${b}, 0.22) 0%, rgba(13, 14, 17, 0) 62%);`;
  });

  // O(log N) binary search over synced lyrics timestamps (zero allocation per tick).
  const activeLineIndex = $derived.by(() => {
    const synced = lyrics?.synced;
    if (!synced || synced.length === 0) return -1;
    const target = progressMs + 180;
    let lo = 0;
    let hi = synced.length - 1;
    let ans = -1;
    while (lo <= hi) {
      const mid = (lo + hi) >>> 1;
      if (synced[mid].timeMs <= target) {
        ans = mid;
        lo = mid + 1;
      } else {
        hi = mid - 1;
      }
    }
    return ans;
  });

  // Immediately release lyric DOM & references when F11 closes so closed overlay holds 0 RAM.
  $effect(() => {
    if (!open) {
      untrack(() => {
        lyrics = null;
        lastTrackUri = null;
        lineEls = [];
        chromeIdle = false;
        lastScrolledIdx = -1;
      });
    }
  });

  // Keyboard shortcuts while F11 is open (Esc, Space, L for lyrics, Left/Right seek ±5s).
  $effect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if (e.key === "l" || e.key === "L") {
        e.preventDefault();
        showLyrics = !showLyrics;
      } else if (e.key === "ArrowLeft" && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        void spotifyStore.seekTo(Math.max(0, (spotifyStore.playback?.progressMs ?? 0) - 5000));
      } else if (e.key === "ArrowRight" && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        const dur = spotifyStore.playback?.track?.durationMs ?? 0;
        void spotifyStore.seekTo(
          Math.min(dur, (spotifyStore.playback?.progressMs ?? 0) + 5000)
        );
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Idle top-chrome auto-hide after 3.2s without pointer activity (zero rAF loop).
  $effect(() => {
    if (!open) return;
    let idleTimer: ReturnType<typeof setTimeout> | null = null;
    const scheduleIdle = () => {
      if (chromeIdle) chromeIdle = false;
      if (idleTimer) clearTimeout(idleTimer);
      idleTimer = setTimeout(() => {
        chromeIdle = true;
      }, 3200);
    };
    scheduleIdle();
    window.addEventListener("pointermove", scheduleIdle, { passive: true });
    window.addEventListener("pointerdown", scheduleIdle, { passive: true });
    return () => {
      if (idleTimer) clearTimeout(idleTimer);
      window.removeEventListener("pointermove", scheduleIdle);
      window.removeEventListener("pointerdown", scheduleIdle);
    };
  });

  // Fetch lyrics only when F11 is open AND lyrics pane is enabled.
  $effect(() => {
    if (!open || !track || !lyricsEnabled) return;
    const uri = track.uri;
    untrack(() => {
      if (uri === lastTrackUri) return;
      lastTrackUri = uri;
      lastScrolledIdx = -1;
      lyrics = null;
      lineEls = [];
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

  // Scroll only when activeLineIndex actually changes; instant jump in Eco Mode (0 GPU animation).
  $effect(() => {
    if (!open || !lyricsEnabled) return;
    const idx = activeLineIndex;
    if (idx >= 0 && idx !== lastScrolledIdx && lineEls[idx]) {
      lastScrolledIdx = idx;
      lineEls[idx]?.scrollIntoView({
        behavior: appState.ecoMode ? "auto" : "smooth",
        block: "center",
      });
    }
  });

  function handleWindowDragMouseDown(e: MouseEvent) {
    if (e.button !== 0 || e.detail > 1 || !isTauriRuntime()) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("button, input, a, [role='button'], .spox-f11-lyrics")) {
      return;
    }
    e.preventDefault();
    void getCurrentWindow().startDragging();
  }

  function handleToggleMaximize(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (target?.closest("button, input, a") || !isTauriRuntime()) return;
    void getCurrentWindow().toggleMaximize();
  }

  function formatTime(ms: number): string {
    const total = Math.max(0, Math.floor(ms / 1000));
    const min = Math.floor(total / 60);
    const sec = total % 60;
    return `${min}:${sec.toString().padStart(2, "0")}`;
  }
</script>

{#if open}
  <div
    data-tauri-drag-region
    onmousedown={handleWindowDragMouseDown}
    class="spox-f11-root fixed inset-0 z-[70] flex flex-col justify-between bg-[#0d0e11] p-8 text-[#eceef2] outline-none sm:p-12"
    style={bgStyle}
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-label="Tam Ekran Oynatıcı"
  >
    <!-- Top bar (draggable window region so user can move Spox freely in F11 mode) -->
    <div
      data-tauri-drag-region
      role="presentation"
      ondblclick={handleToggleMaximize}
      class="flex cursor-grab items-center justify-between select-none transition-opacity duration-300 active:cursor-grabbing {chromeIdle
        ? 'opacity-0'
        : 'opacity-100'}"
    >
      <div
        data-tauri-drag-region
        class="flex items-center gap-2.5 text-xs font-medium tracking-wider text-[#989da8] uppercase"
      >
        <span class="h-2 w-2 rounded-full bg-[#38d9e8]"></span>
        <span data-tauri-drag-region>Spox • Şimdi Çalıyor</span>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          onclick={() => (showLyrics = !showLyrics)}
          class="inline-flex cursor-pointer items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs transition-colors {lyricsEnabled
            ? 'bg-white/[0.1] text-white'
            : 'bg-white/[0.05] text-[#989da8] hover:bg-white/[0.1] hover:text-white'}"
          title="Şarkı sözlerini göster/gizle (L)"
        >
          <Icon name="lyrics" size={13} />
          <span>Sözler</span>
        </button>
        <button
          type="button"
          onclick={() => appState.toggleEcoMode()}
          class="inline-flex cursor-pointer items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs transition-colors {appState.ecoMode
            ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/30'
            : 'bg-white/[0.05] text-[#989da8] hover:bg-white/[0.1] hover:text-white'}"
          title="Eco Modunu Aç/Kapat"
        >
          <Icon name="leaf" size={13} />
          <span>Eco</span>
        </button>
        <button
          type="button"
          onclick={onClose}
          class="inline-flex cursor-pointer items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.12] hover:text-white"
          title="Tam ekrandan çık (Esc / F11)"
        >
          <Icon name="close" size={14} />
          <span>Kapat (Esc)</span>
        </button>
      </div>
    </div>

    <!-- Center Stage -->
    <div
      class="mx-auto grid w-full max-w-5xl min-h-0 flex-1 items-center gap-10 py-8 {lyricsEnabled
        ? 'grid-cols-1 md:grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)]'
        : 'grid-cols-1 justify-items-center'}"
    >
      <!-- Left (or Centered when lyrics hidden): Big Cover + Track Info -->
      <div
        class="flex flex-col items-center text-center {lyricsEnabled
          ? 'md:items-start md:text-left'
          : ''}"
      >
        {#if track?.albumImageUrl}
          <img
            src={cachedCoverUrl(track.albumImageUrl)}
            alt={track.albumName}
            decoding="async"
            class="h-64 w-64 rounded-3xl object-cover ring-1 ring-white/[0.1] sm:h-76 sm:w-76 {appState.ecoMode
              ? ''
              : 'shadow-2xl'}"
          />
        {:else}
          <div class="flex h-64 w-64 items-center justify-center rounded-3xl bg-white/[0.05] text-[#6d727e] sm:h-76 sm:w-76">
            <Icon name="music" size={48} />
          </div>
        {/if}

        <div
          class="mt-6 flex w-full max-w-md items-start gap-3 {lyricsEnabled
            ? 'justify-between'
            : 'justify-center'}"
        >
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

      <!-- Right: Synced Lyrics (completely unmounted when hidden or paused in Eco Mode) -->
      {#if lyricsEnabled}
        <div class="spox-f11-lyrics no-scrollbar hidden max-h-[58vh] flex-col overflow-y-auto pr-2 md:flex">
          {#if lyrics && lyrics.synced.length > 0}
            <div class="space-y-3.5 py-12">
              {#each lyrics.synced as line, i (line.timeMs + ":" + i)}
                <button
                  bind:this={lineEls[i]}
                  type="button"
                  onclick={() => void spotifyStore.seekTo(line.timeMs)}
                  class="spox-cv-lyric block w-full text-left text-xl leading-snug font-semibold transition-colors duration-150 {i === activeLineIndex
                    ? 'text-white'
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
              Bu parça için senkronize şarkı sözü bulunamadı.
            </div>
          {/if}
        </div>
      {/if}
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
          class="flex h-12 w-12 items-center justify-center rounded-full bg-white text-[#111214] transition-transform hover:scale-105 active:scale-95 {appState.ecoMode
            ? ''
            : 'shadow-lg'}"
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
