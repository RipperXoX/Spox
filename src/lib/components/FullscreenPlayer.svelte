<script lang="ts">
  import { untrack } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { cachedCoverUrl, getLyrics, isTauriRuntime, type LyricsResult } from "../ipc/commands";
  import { appState, FULLSCREEN_BACKGROUNDS } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { FULLSCREEN_KEY, IS_MAC } from "../platform";
  import FullscreenBackdrop from "./FullscreenBackdrop.svelte";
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
  let choosingBackground = $state(false);
  let lastScrolled = "";

  const track = $derived(spotifyStore.playback?.track ?? null);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const progressMs = $derived(isSeeking ? seekDraftMs : (spotifyStore.playback?.progressMs ?? 0));
  const durationMs = $derived(track?.durationMs ?? 0);
  const liked = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);
  const volumePercent = $derived(spotifyStore.muted ? 0 : spotifyStore.lastVolume);
  const lyricsEnabled = $derived(
    showLyrics && (!(appState.ecoMode && appState.ecoMinimalPanels) || ecoLyricsOverride)
  );

  const lyricsMissing = $derived(Boolean(lyrics && lyrics.synced.length === 0 && !lyrics.plain));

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
        choosingBackground = false;
        lastScrolled = "";
      });
    }
  });

  $effect(() => {
    if (!appState.ecoMode) {
      ecoLyricsOverride = false;
    }
  });

  // Keyboard shortcuts while F11 is open (Esc, L for lyrics, C for cover, B for the background, Left/Right seek ±5s).
  $effect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (choosingBackground) choosingBackground = false;
        else onClose();
      } else if (e.key === "b" || e.key === "B") {
        e.preventDefault();
        const at = FULLSCREEN_BACKGROUNDS.findIndex((b) => b.value === appState.fullscreenBackground);
        const next = FULLSCREEN_BACKGROUNDS[(at + 1) % FULLSCREEN_BACKGROUNDS.length];
        appState.setFullscreenBackground(next.value);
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

  let idleTimer: ReturnType<typeof setTimeout> | null = null;

  function wakeChrome() {
    chromeIdle = false;
    if (idleTimer) clearTimeout(idleTimer);
    idleTimer = setTimeout(() => {
      if (!isSeeking && !choosingBackground) chromeIdle = true;
    }, 2400);
  }

  function hideChrome() {
    if (idleTimer) {
      clearTimeout(idleTimer);
      idleTimer = null;
    }
    if (!isSeeking && !choosingBackground) chromeIdle = true;
  }

  // Show top & bottom controls only when pointer is over the app; hide immediately on mouse leave or 2.4s idle.
  $effect(() => {
    if (!open) return;
    untrack(() => wakeChrome());
    const onDocMouseOut = (e: MouseEvent) => {
      if (!e.relatedTarget) hideChrome();
    };
    document.addEventListener("mouseout", onDocMouseOut);
    window.addEventListener("blur", hideChrome);
    return () => {
      if (idleTimer) {
        clearTimeout(idleTimer);
        idleTimer = null;
      }
      document.removeEventListener("mouseout", onDocMouseOut);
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
      lastScrolled = "";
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
    // The other layout has lines of its own, so the place has to be found again.
    const place = `${showCover}:${idx}`;
    if (idx >= 0 && place !== lastScrolled && lineEls[idx]) {
      const sameLayout = lastScrolled.startsWith(`${showCover}:`);
      lastScrolled = place;
      lineEls[idx]?.scrollIntoView({
        behavior: appState.ecoMode || !sameLayout ? "auto" : "smooth",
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
    // On macOS, Tauri's drag region already answers the double-click.
    if (target?.closest("button, input, a") || !isTauriRuntime() || IS_MAC) return;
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
    onpointerenter={wakeChrome}
    onpointermove={wakeChrome}
    onpointerleave={hideChrome}
    onmouseleave={hideChrome}
    class="spox-f11-root fixed inset-0 z-[70] flex flex-col justify-between gap-4 overflow-hidden bg-[#0d0e11] p-5 text-[#eceef2] outline-none sm:p-8 lg:p-10"
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-label="Tam Ekran Oynatıcı"
  >
    <FullscreenBackdrop
      kind={appState.fullscreenBackground}
      coverUrl={track?.albumImageUrl ?? null}
      moving={playing}
    />

    <!-- Top bar (draggable window region so user can move Spox freely in F11 mode) -->
    <div
      data-tauri-drag-region
      role="presentation"
      ondblclick={handleToggleMaximize}
      class="relative z-20 flex shrink-0 cursor-grab items-center justify-between select-none transition-opacity duration-200 active:cursor-grabbing {chromeIdle
        ? 'pointer-events-none opacity-0'
        : 'opacity-100'}"
    >
      <div
        data-tauri-drag-region
        class="flex items-center gap-2.5 text-xs font-medium tracking-wider text-[#989da8] uppercase {IS_MAC
          ? 'pl-16'
          : ''}"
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
        <div class="relative">
          <button
            type="button"
            aria-expanded={choosingBackground}
            disabled={appState.ecoMode}
            onclick={() => (choosingBackground = !choosingBackground)}
            class="inline-flex cursor-pointer items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs transition-colors disabled:pointer-events-none disabled:opacity-40 {choosingBackground
              ? 'bg-white/[0.1] text-white'
              : 'bg-white/[0.05] text-[#989da8] hover:bg-white/[0.1] hover:text-white'}"
            title="Arka planı seç (B)"
          >
            <Icon name="image" size={13} />
            <span>Arka plan</span>
          </button>
          {#if choosingBackground}
            <button
              type="button"
              class="fixed inset-0 cursor-default"
              aria-label="Arka plan seçimini kapat"
              onclick={() => (choosingBackground = false)}
            ></button>
            <div
              class="spox-pop-enter absolute top-[calc(100%+10px)] right-0 grid w-80 cursor-default grid-cols-2 gap-2.5 rounded-2xl bg-[#1a1c22] p-3 normal-case shadow-[0_22px_56px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.1]"
            >
              {#each FULLSCREEN_BACKGROUNDS as background (background.value)}
                {@const active = appState.fullscreenBackground === background.value}
                <button
                  type="button"
                  aria-pressed={active}
                  onclick={() => appState.setFullscreenBackground(background.value)}
                  class="group cursor-pointer text-left"
                >
                  <span
                    class="relative block h-20 overflow-hidden rounded-xl"
                    style="background-color: var(--theme-0);"
                  >
                    <FullscreenBackdrop kind={background.value} coverUrl={track?.albumImageUrl ?? null} moving={false} />
                    <span
                      class="absolute inset-0 rounded-xl ring-inset {active
                        ? 'ring-2 ring-[#38d9e8]'
                        : 'ring-1 ring-white/[0.1]'}"
                    ></span>
                  </span>
                  <span
                    class="mt-1.5 block text-[11.5px] font-medium {active
                      ? 'text-[#eceef2]'
                      : 'text-[#8e939f] group-hover:text-[#eceef2]'}"
                  >
                    {background.label}
                  </span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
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
          title={`Tam ekrandan çık (Esc / ${FULLSCREEN_KEY})`}
        >
          <Icon name="close" size={14} />
          <span>Kapat (Esc)</span>
        </button>
      </div>
    </div>

    {#snippet syncedLines(synced: LyricsResult["synced"], centered: boolean)}
      <div class="py-[44vh]">
        {#each synced as line, i (line.timeMs + ":" + i)}
          {@const distance = i - activeLineIndex}
          <button
            bind:this={lineEls[i]}
            type="button"
            onclick={() => void spotifyStore.seekTo(line.timeMs)}
            class="spox-cv-lyric spox-f11-line block w-full cursor-pointer {centered
              ? 'text-center'
              : 'text-left'} {distance === 0
              ? 'is-active'
              : activeLineIndex >= 0 && Math.abs(distance) === 1
                ? 'is-near'
                : distance < 0
                  ? 'is-past'
                  : ''}"
          >
            {line.text || "♪"}
          </button>
        {/each}
      </div>
    {/snippet}

    <!-- Center Stage -->
    {#if !showCover && lyricsEnabled && !lyricsMissing}
      <!-- Only the lyrics, as large as the screen allows -->
      <div
        class="spox-f11-lyrics is-cinema spox-lyrics-mask no-scrollbar relative mx-auto min-h-0 w-full max-w-[min(92vw,1700px)] flex-1 overflow-x-hidden overflow-y-auto"
      >
        {#if lyrics && lyrics.synced.length > 0}
          {@render syncedLines(lyrics.synced, true)}
        {:else if lyrics?.plain}
          <div
            class="mx-auto max-w-5xl py-[12vh] text-center text-[clamp(1.25rem,2.6vw,2.5rem)] leading-relaxed font-semibold whitespace-pre-line text-white/80"
          >
            {lyrics.plain}
          </div>
        {/if}
      </div>
    {:else}
      {@const beside = lyricsEnabled && !lyricsMissing}
      <div
        class="relative mx-auto grid min-h-0 w-full max-w-[min(94vw,1720px)] flex-1 items-center gap-8 overflow-hidden lg:gap-[5vw] {beside
          ? 'grid-cols-1 md:grid-cols-[auto_minmax(0,1fr)]'
          : 'grid-cols-1 justify-items-center'}"
      >
        <div
          class="flex min-h-0 min-w-0 flex-col items-center text-center {beside ? 'md:items-start md:text-left' : ''}"
          style="width: {beside ? 'clamp(180px, min(56vh, 33vw), 640px)' : 'min(100%, 900px)'};"
        >
          {#if showCover}
            {#if track?.albumImageUrl}
              <img
                src={cachedCoverUrl(track.albumImageUrl)}
                alt={track.albumName}
                decoding="async"
                style="width: clamp(180px, min(56vh, 33vw), 640px);"
                class="aspect-square max-w-full shrink-0 rounded-3xl object-cover {appState.ecoMode
                  ? ''
                  : 'shadow-[0_30px_80px_rgba(0,0,0,0.45)]'}"
              />
            {:else}
              <div
                style="width: clamp(180px, min(56vh, 33vw), 640px);"
                class="flex aspect-square max-w-full shrink-0 items-center justify-center rounded-3xl bg-white/[0.05] text-[#6d727e]"
              >
                <Icon name="music" size={56} />
              </div>
            {/if}
          {/if}

          <div class="w-full {showCover ? 'mt-6' : ''}">
            <h1
              class="line-clamp-2 leading-[1.15] font-bold tracking-tight text-balance text-white {showCover
                ? 'text-[clamp(1.35rem,2.1vw,2.6rem)]'
                : 'text-[clamp(2rem,5vw,5.5rem)]'}"
            >
              {track?.name ?? "Çalan parça yok"}
            </h1>
            <p class="mt-1.5 truncate text-[clamp(0.9rem,1.15vw,1.35rem)] text-white/75">
              {track ? track.artists.join(", ") : "Bir parça seçin"}
            </p>
            {#if track && lyricsEnabled && lyricsMissing}
              <p class="mt-4 text-sm text-white/56">Bu parçanın sözleri bulunamadı.</p>
            {/if}
          </div>
        </div>

        <!-- Not in the page at all when hidden or paused in Eco mode -->
        {#if beside}
          <div
            class="spox-f11-lyrics spox-lyrics-mask no-scrollbar hidden h-full min-h-0 overflow-x-hidden overflow-y-auto md:block"
          >
            {#if lyrics && lyrics.synced.length > 0}
              {@render syncedLines(lyrics.synced, false)}
            {:else if lyrics?.plain}
              <div
                class="py-[10vh] text-[clamp(1.1rem,1.7vw,1.9rem)] leading-relaxed font-semibold whitespace-pre-line text-white/80"
              >
                {lyrics.plain}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    <!-- Bottom Controls (shown on hover over app, hidden when pointer leaves or idle) -->
    <div
      class="relative z-10 mx-auto w-full max-w-4xl shrink-0 space-y-2.5 transition-opacity duration-200 {chromeIdle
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

      <div class="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-3">
        <!-- Without the cover this is the only place that names the song. -->
        <div class="flex min-w-0 items-center gap-3">
          {#if track && !showCover && lyricsEnabled && !lyricsMissing}
            {#if track.albumImageUrl}
              <img src={cachedCoverUrl(track.albumImageUrl, 48)} alt="" class="h-12 w-12 shrink-0 rounded-lg object-cover" />
            {/if}
            <div class="min-w-0">
              <div class="truncate text-sm font-semibold text-white">{track.name}</div>
              <div class="truncate text-xs text-white/75">{track.artists.join(", ")}</div>
            </div>
          {/if}
        </div>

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
            class="flex h-12 w-12 items-center justify-center rounded-full bg-[#eceef2] text-[#111214] transition-transform hover:scale-105 active:scale-95 {appState.ecoMode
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
