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
  let ecoLyricsOverride = $state(false);
  let showCover = $state(true);
  let chromeIdle = $state(false);
  let lastScrolledIdx = -1;

  const track = $derived(spotifyStore.playback?.track ?? null);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const progressMs = $derived(isSeeking ? seekDraftMs : (spotifyStore.playback?.progressMs ?? 0));
  const durationMs = $derived(track?.durationMs ?? 0);
  const liked = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);
  const volumePercent = $derived(spotifyStore.muted ? 0 : spotifyStore.lastVolume);
  const lyricsEnabled = $derived(
    showLyrics && (!(appState.ecoMode && appState.ecoMinimalPanels) || ecoLyricsOverride)
  );

  function toggleLyrics() {
    if (lyricsEnabled) {
      showLyrics = false;
      ecoLyricsOverride = false;
    } else {
      showLyrics = true;
      if (appState.ecoMode && appState.ecoMinimalPanels) {
        ecoLyricsOverride = true;
      }
    }
  }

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
        ecoLyricsOverride = false;
        chromeIdle = false;
        lastScrolledIdx = -1;
      });
    }
  });

  $effect(() => {
    if (!appState.ecoMode) {
      ecoLyricsOverride = false;
    }
  });

  // Keyboard shortcuts while F11 is open (Esc, L for lyrics, C for cover, Left/Right seek ±5s).
  $effect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if (e.key === "l" || e.key === "L") {
        e.preventDefault();
        toggleLyrics();
      } else if (e.key === "c" || e.key === "C") {
        e.preventDefault();
        showCover = !showCover;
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

  // Show top & bottom controls only when pointer is over the app; hide on mouseleave or 2.6s idle.
  $effect(() => {
    if (!open) return;
    let idleTimer: ReturnType<typeof setTimeout> | null = null;
    const wakeChrome = () => {
      if (chromeIdle) chromeIdle = false;
      if (idleTimer) clearTimeout(idleTimer);
      idleTimer = setTimeout(() => {
        if (!isSeeking) chromeIdle = true;
      }, 2600);
    };
    const hideChrome = () => {
      if (idleTimer) clearTimeout(idleTimer);
      if (!isSeeking) chromeIdle = true;
    };
    wakeChrome();
    window.addEventListener("pointermove", wakeChrome, { passive: true });
    window.addEventListener("pointerdown", wakeChrome, { passive: true });
    document.documentElement.addEventListener("pointerenter", wakeChrome, { passive: true });
    document.documentElement.addEventListener("mouseleave", hideChrome, { passive: true });
    window.addEventListener("blur", hideChrome);
    return () => {
      if (idleTimer) clearTimeout(idleTimer);
      window.removeEventListener("pointermove", wakeChrome);
      window.removeEventListener("pointerdown", wakeChrome);
      document.documentElement.removeEventListener("pointerenter", wakeChrome);
      document.documentElement.removeEventListener("mouseleave", hideChrome);
      window.removeEventListener("blur", hideChrome);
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
    class="spox-f11-root fixed inset-0 z-[70] flex flex-col justify-between gap-4 overflow-hidden bg-[#0d0e11] p-5 text-[#eceef2] outline-none sm:p-8 lg:p-10"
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
      class="relative z-10 flex shrink-0 cursor-grab items-center justify-between select-none transition-opacity duration-200 active:cursor-grabbing {chromeIdle
        ? 'pointer-events-none opacity-0'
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
          onclick={() => (showCover = !showCover)}
          class="inline-flex cursor-pointer items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs transition-colors {showCover
            ? 'bg-white/[0.1] text-white'
            : 'bg-white/[0.05] text-[#989da8] hover:bg-white/[0.1] hover:text-white'}"
          title="Albüm kapağını göster/gizle (C)"
        >
          <Icon name="disc" size={13} />
          <span>Kapak</span>
        </button>
        <button
          type="button"
          onclick={toggleLyrics}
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
    {#if !showCover && lyricsEnabled}
      <!-- Centered Cinema Lyrics Layout (when Cover is hidden) -->
      <div class="mx-auto flex w-full max-w-3xl min-h-0 flex-1 flex-col items-center overflow-hidden">
        <!-- Compact centered track header -->
        <div class="mb-3 max-w-full shrink-0 text-center">
          <h1 class="truncate text-lg font-semibold tracking-tight text-white sm:text-xl">
            {track?.name ?? "Çalan parça yok"}
          </h1>
          <p class="truncate text-xs text-[#989da8] sm:text-[13px]">
            {track ? track.artists.join(", ") : "Bir parça seçin"}{track?.albumName
              ? ` • ${track.albumName}`
              : ""}
          </p>
        </div>

        <!-- Centered animated lyrics -->
        <div class="spox-f11-lyrics spox-lyrics-mask no-scrollbar flex h-full max-h-full min-h-0 w-full flex-col overflow-y-auto px-4">
          {#if lyrics && lyrics.synced.length > 0}
            <div class="space-y-4 py-[20vh]">
              {#each lyrics.synced as line, i (line.timeMs + ":" + i)}
                {@const isActive = i === activeLineIndex}
                {@const isPast = activeLineIndex >= 0 && i < activeLineIndex}
                {@const isNear = activeLineIndex >= 0 && Math.abs(i - activeLineIndex) === 1}
                <button
                  bind:this={lineEls[i]}
                  type="button"
                  onclick={() => void spotifyStore.seekTo(line.timeMs)}
                  class="spox-cv-lyric spox-f11-line block w-full origin-center cursor-pointer text-center text-2xl leading-snug font-bold tracking-tight sm:text-3xl {isActive
                    ? 'is-active'
                    : isNear
                      ? 'is-near'
                      : isPast
                        ? 'is-past'
                        : ''}"
                >
                  {line.text || "♪"}
                </button>
              {/each}
            </div>
          {:else if lyrics?.plain}
            <div class="mx-auto max-w-2xl py-10 text-center whitespace-pre-line text-lg leading-relaxed text-white/80">
              {lyrics.plain}
            </div>
          {:else}
            <div class="my-auto text-center text-sm text-[#787d89]">
              Bu parça için senkronize şarkı sözü bulunamadı.
            </div>
          {/if}
        </div>
      </div>
    {:else}
      <div
        class="mx-auto grid w-full max-w-5xl min-h-0 flex-1 items-center gap-6 overflow-hidden py-1 sm:gap-10 {lyricsEnabled
          ? 'grid-cols-1 md:grid-cols-[minmax(0,0.92fr)_minmax(0,1.25fr)]'
          : 'grid-cols-1 justify-items-center'}"
      >
        <!-- Left (or Centered when lyrics hidden): Big Cover + Track Info -->
        <div
          class="flex min-h-0 flex-col items-center text-center {lyricsEnabled
            ? 'md:items-start md:text-left'
            : ''}"
        >
          {#if showCover}
            {#if track?.albumImageUrl}
              <img
                src={cachedCoverUrl(track.albumImageUrl)}
                alt={track.albumName}
                decoding="async"
                style="width: clamp(136px, 34vh, 288px); height: clamp(136px, 34vh, 288px);"
                class="shrink-0 rounded-3xl object-cover ring-1 ring-white/[0.1] {appState.ecoMode
                  ? ''
                  : 'shadow-2xl'}"
              />
            {:else}
              <div
                style="width: clamp(136px, 34vh, 288px); height: clamp(136px, 34vh, 288px);"
                class="flex shrink-0 items-center justify-center rounded-3xl bg-white/[0.05] text-[#6d727e]"
              >
                <Icon name="music" size={44} />
              </div>
            {/if}
          {/if}

          <div class="w-full max-w-md {showCover ? 'mt-4 sm:mt-5' : ''}">
            <h1 class="truncate text-xl font-bold tracking-tight text-white sm:text-2xl lg:text-3xl">
              {track?.name ?? "Çalan parça yok"}
            </h1>
            <p class="mt-0.5 truncate text-sm text-[#a5aab5]">
              {track ? track.artists.join(", ") : "Bir parça seçin"}
            </p>
            {#if track?.albumName}
              <p class="mt-0.5 truncate text-xs text-[#757a86]">{track.albumName}</p>
            {/if}
          </div>
        </div>

        <!-- Right: Synced Lyrics (completely unmounted when hidden or paused in Eco Mode) -->
        {#if lyricsEnabled}
          <div class="spox-f11-lyrics spox-lyrics-mask no-scrollbar hidden h-full max-h-full min-h-0 flex-col overflow-y-auto px-3 md:flex">
            {#if lyrics && lyrics.synced.length > 0}
              <div class="space-y-3.5 py-[18vh]">
                {#each lyrics.synced as line, i (line.timeMs + ":" + i)}
                  {@const isActive = i === activeLineIndex}
                  {@const isPast = activeLineIndex >= 0 && i < activeLineIndex}
                  {@const isNear = activeLineIndex >= 0 && Math.abs(i - activeLineIndex) === 1}
                  <button
                    bind:this={lineEls[i]}
                    type="button"
                    onclick={() => void spotifyStore.seekTo(line.timeMs)}
                    class="spox-cv-lyric spox-f11-line block w-full origin-center cursor-pointer text-center text-xl leading-snug font-bold tracking-tight sm:text-2xl {isActive
                      ? 'is-active'
                      : isNear
                        ? 'is-near'
                        : isPast
                          ? 'is-past'
                          : ''}"
                  >
                    {line.text || "♪"}
                  </button>
                {/each}
              </div>
            {:else if lyrics?.plain}
              <div class="py-8 text-center whitespace-pre-line text-base leading-relaxed text-white/75">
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
    {/if}

    <!-- Bottom Controls (shown on hover over app, hidden when pointer leaves or idle) -->
    <div
      class="relative z-10 mx-auto w-full max-w-3xl shrink-0 space-y-2.5 transition-opacity duration-200 {chromeIdle
        ? 'pointer-events-none opacity-0'
        : 'opacity-100'}"
    >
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

      <div class="grid grid-cols-[1fr_auto_1fr] items-center gap-3">
        <div></div>

        <div class="flex items-center justify-center gap-3 sm:gap-4">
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
          {#if track}
            <button
              type="button"
              onclick={() => void spotifyStore.toggleLikeTrack(track)}
              class="flex h-10 w-10 items-center justify-center rounded-full transition-colors hover:bg-white/[0.08] {liked
                ? 'text-[#2ec26b]'
                : 'text-[#989da8] hover:text-white'}"
              title={liked ? "Beğenilenlerden çıkar" : "Beğen"}
              aria-label="Beğen"
            >
              <Icon name={liked ? "heart-filled" : "heart"} size={17} />
            </button>
          {/if}
        </div>

        <!-- Compact volume control -->
        <div class="flex items-center justify-end gap-2">
          <button
            type="button"
            onclick={() => void spotifyStore.toggleMute()}
            class="flex h-8 w-8 items-center justify-center rounded-full text-[#989da8] transition-colors hover:bg-white/[0.08] hover:text-white"
            title={spotifyStore.muted ? "Sesi aç" : "Sesi kapat"}
            aria-label="Ses"
          >
            <Icon name={spotifyStore.muted || volumePercent === 0 ? "volume-mute" : "volume"} size={15} />
          </button>
          <input
            type="range"
            min="0"
            max="100"
            value={volumePercent}
            oninput={(e) => {
              const v = Number((e.currentTarget as HTMLInputElement).value);
              void spotifyStore.changeVolume(v);
            }}
            style="--progress: {volumePercent}%;"
            class="spox-slider w-20 sm:w-24"
            aria-label="Ses seviyesi"
          />
        </div>
      </div>
    </div>
  </div>
{/if}
