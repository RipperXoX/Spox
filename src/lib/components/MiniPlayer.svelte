<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { LogicalSize } from "@tauri-apps/api/dpi";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import {
    cachedCoverUrl,
    extractCoverTint,
    isTauriRuntime,
    openMainWindow,
    type CoverTint,
  } from "../ipc/commands";
  import Icon from "./Icon.svelte";

  let winHeight = $state(typeof window !== "undefined" ? window.innerHeight : 104);
  let alwaysOnTop = $state(true);
  let isSeeking = $state(false);
  let seekDraftMs = $state(0);
  let isDraggingVolume = $state(false);
  let volumeDraft = $state(70);
  let coverTint = $state<CoverTint | null>(null);
  let lastTintUrl = $state<string | null>(null);

  const track = $derived(spotifyStore.playback?.track ?? null);
  const activeDevice = $derived(spotifyStore.playback?.device ?? null);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const likedCurrent = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);

  const displayedProgress = $derived(
    isSeeking ? seekDraftMs : (spotifyStore.playback?.progressMs ?? 0)
  );
  const progressPct = $derived.by(() => {
    if (!track || track.durationMs <= 0) return 0;
    return Math.min(100, Math.max(0, (displayedProgress / track.durationMs) * 100));
  });

  const displayedVolume = $derived(
    isDraggingVolume
      ? volumeDraft
      : spotifyStore.muted
        ? 0
        : (activeDevice?.volumePercent ?? spotifyStore.localEngine?.volumePercent ?? 70)
  );

  // Adaptive layout mode driven by live window height (works with both drag-resize and preset buttons)
  const layoutMode = $derived<"compact" | "medium" | "card">(
    winHeight >= 255 ? "card" : winHeight >= 138 ? "medium" : "compact"
  );

  const ambientStyle = $derived.by(() => {
    if (!coverTint || appState.ecoMode || !appState.ambientTintEnabled) return "";
    const { r, g, b } = coverTint;
    const alpha = layoutMode === "card" ? 0.22 : 0.14;
    return `background-image: radial-gradient(circle at 25% 18%, rgba(${r}, ${g}, ${b}, ${alpha}) 0%, rgba(21, 22, 25, 0) 72%);`;
  });

  function formatTime(ms: number): string {
    const totalSec = Math.max(0, Math.floor(ms / 1000));
    const m = Math.floor(totalSec / 60);
    const s = totalSec % 60;
    return `${m}:${s.toString().padStart(2, "0")}`;
  }

  $effect(() => {
    const url = track?.albumImageUrl ?? null;
    if (!url) {
      lastTintUrl = null;
      coverTint = null;
      return;
    }
    if (url === lastTintUrl || appState.ecoMode) return;
    lastTintUrl = url;
    void extractCoverTint(url).then((tint) => {
      if (lastTintUrl === url) coverTint = tint;
    });
  });

  onMount(() => {
    void spotifyStore.bootstrapMini();

    const onResize = () => {
      winHeight = window.innerHeight;
    };
    window.addEventListener("resize", onResize);

    // Sync theme, accent color, and liked tracks live if changed from main window
    const onStorage = (e: StorageEvent) => {
      if (e.key === "spox:ui-settings:v1" && e.newValue) {
        try {
          const parsed = JSON.parse(e.newValue) as {
            theme?: Parameters<typeof appState.setTheme>[0];
            accentColor?: string;
          };
          if (parsed.theme) appState.setTheme(parsed.theme);
          if (parsed.accentColor) appState.setAccentColor(parsed.accentColor);
        } catch {
          // ignore
        }
      } else if (e.key === "spox:likeSync" && e.newValue) {
        try {
          const parsed = JSON.parse(e.newValue) as { id?: string; liked?: boolean };
          if (parsed.id && typeof parsed.liked === "boolean") {
            spotifyStore.likedIds = { ...spotifyStore.likedIds, [parsed.id]: parsed.liked };
          }
        } catch {
          // ignore
        }
      }
    };
    window.addEventListener("storage", onStorage);

    const pollId = setInterval(() => {
      if (!document.hidden && spotifyStore.isAuthenticated) {
        void spotifyStore.refreshPlayback();
      }
    }, 6000);

    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("storage", onStorage);
      clearInterval(pollId);
    };
  });

  // Smooth local progress ticker while playing in MiniPlayer window.
  $effect(() => {
    if (!playing) return;
    let lastTick = performance.now();
    const id = setInterval(() => {
      const now = performance.now();
      const delta = Math.max(0, Math.min(2000, Math.round(now - lastTick)));
      lastTick = now;
      if (
        document.hidden ||
        isSeeking ||
        !spotifyStore.playback?.track ||
        !spotifyStore.playback.isPlaying
      ) {
        return;
      }
      spotifyStore.playback.progressMs = Math.min(
        spotifyStore.playback.progressMs + delta,
        spotifyStore.playback.track.durationMs
      );
    }, 400);
    return () => clearInterval(id);
  });

  async function cycleSizePreset() {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    if (layoutMode === "compact") {
      await win.setSize(new LogicalSize(400, 172));
    } else if (layoutMode === "medium") {
      await win.setSize(new LogicalSize(316, 412));
    } else {
      await win.setSize(new LogicalSize(360, 104));
    }
  }

  async function togglePin() {
    alwaysOnTop = !alwaysOnTop;
    if (isTauriRuntime()) {
      await getCurrentWindow().setAlwaysOnTop(alwaysOnTop);
    }
  }

  async function closeMini() {
    if (isTauriRuntime()) {
      await getCurrentWindow().close();
    }
  }

  async function expandMain() {
    await openMainWindow();
  }

  const sizePresetTitle = $derived(
    layoutMode === "compact"
      ? "Orta boyuta büyüt"
      : layoutMode === "medium"
        ? "Albüm kartı moduna büyüt"
        : "Kompakt çubuğa küçült"
  );
</script>

<div
  class="spox-view-enter relative flex h-screen w-screen flex-col overflow-hidden bg-[#151619] text-[#eceef2] ring-1 ring-white/[0.09] select-none"
  style={ambientStyle}
>
  {#if layoutMode === "compact"}
    <!-- COMPACT BAR MODE (< 138px height) -->
    <div data-tauri-drag-region class="flex min-h-0 flex-1 items-center gap-2.5 px-3">
      {#if track?.albumImageUrl}
        <img
          src={cachedCoverUrl(track.albumImageUrl)}
          alt={track.albumName}
          class="pointer-events-none h-12 w-12 shrink-0 rounded-xl bg-white/[0.05] object-cover shadow-sm"
        />
      {:else}
        <div
          class="pointer-events-none flex h-12 w-12 shrink-0 items-center justify-center rounded-xl bg-[#202228] text-[#6d727e]"
        >
          <Icon name="music" size={18} />
        </div>
      {/if}

      <div data-tauri-drag-region class="min-w-0 flex-1">
        <div data-tauri-drag-region class="truncate text-[13px] font-medium text-[#eceef2]">
          {track?.name ?? "Spox"}
        </div>
        <div data-tauri-drag-region class="truncate text-[11px] text-[#838894]">
          {track ? track.artists.join(", ") : "Çalan parça yok"}
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-0.5">
        {#if track && spotifyStore.isAuthenticated}
          <button
            type="button"
            onclick={() => spotifyStore.toggleLikeTrack(track)}
            class="flex h-7 w-7 items-center justify-center rounded-lg transition-all duration-150 hover:bg-white/[0.07] active:scale-90 {likedCurrent
              ? 'text-[#2ec26b]'
              : 'text-[#7d828e] hover:text-white'}"
            title={likedCurrent ? "Beğenilenlerden çıkar" : "Beğen"}
            aria-label="Beğen"
          >
            <Icon name={likedCurrent ? "heart-filled" : "heart"} size={13} />
          </button>
        {/if}

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.previous()}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-[#9a9fa8] transition-colors hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
          aria-label="Önceki"
        >
          <Icon name="prev" size={13} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.togglePlayPause()}
          class="flex h-8 w-8 items-center justify-center rounded-full bg-[#eceef2] text-[#111214] transition-all duration-150 hover:scale-[1.06] hover:bg-white active:scale-95 disabled:opacity-40"
          aria-label="Oynat / Duraklat"
        >
          <Icon name={playing ? "pause" : "play"} size={13} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.next()}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-[#9a9fa8] transition-colors hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
          aria-label="Sonraki"
        >
          <Icon name="next" size={13} />
        </button>
      </div>

      <div class="grid shrink-0 grid-cols-2 gap-0.5 pl-0.5">
        <button
          type="button"
          onclick={cycleSizePreset}
          class="flex h-5 w-5 items-center justify-center rounded text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
          title={sizePresetTitle}
          aria-label={sizePresetTitle}
        >
          <Icon name="mini" size={11} />
        </button>
        <button
          type="button"
          onclick={closeMini}
          class="flex h-5 w-5 items-center justify-center rounded text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
          title="Mini oynatıcıyı kapat"
          aria-label="Kapat"
        >
          <Icon name="close" size={11} />
        </button>
        <button
          type="button"
          onclick={togglePin}
          class="flex h-5 w-5 items-center justify-center rounded transition-colors hover:bg-white/[0.08] {alwaysOnTop
            ? 'text-[#38d9e8]'
            : 'text-[#6f7480] hover:text-[#eceef2]'}"
          title={alwaysOnTop ? "Her zaman üstte (Açık)" : "Her zaman üstte (Kapalı)"}
          aria-label="Her zaman üstte"
        >
          <Icon name="pin" size={10} />
        </button>
        <button
          type="button"
          onclick={expandMain}
          class="flex h-5 w-5 items-center justify-center rounded text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
          title="Ana pencereyi aç"
          aria-label="Ana pencereyi aç"
        >
          <Icon name="maximize" size={10} />
        </button>
      </div>
    </div>

    <!-- Interactive seek bar along bottom -->
    {#if track}
      <div class="px-2 pb-1.5">
        <input
          type="range"
          min="0"
          max={track.durationMs}
          value={displayedProgress}
          style="--progress: {progressPct}%;"
          onpointerdown={(e) => {
            isSeeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          oninput={(e) => {
            isSeeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          onchange={(e) => {
            const targetMs = Number((e.currentTarget as HTMLInputElement).value);
            seekDraftMs = targetMs;
            void spotifyStore.seekTo(targetMs);
            isSeeking = false;
          }}
          onpointercancel={() => (isSeeking = false)}
          class="spox-slider block w-full"
          aria-label="Parça konumu"
        />
      </div>
    {:else}
      <div class="h-[3px] w-full bg-white/[0.07]"></div>
    {/if}
  {:else if layoutMode === "medium"}
    <!-- MEDIUM MODE (138px – 254px height) -->
    <div class="flex min-h-0 flex-1 flex-col justify-between p-3.5">
      <div data-tauri-drag-region class="flex items-start gap-3">
        {#if track?.albumImageUrl}
          <img
            src={cachedCoverUrl(track.albumImageUrl)}
            alt={track.albumName}
            class="pointer-events-none h-16 w-16 shrink-0 rounded-xl bg-white/[0.05] object-cover shadow-md"
          />
        {:else}
          <div
            class="pointer-events-none flex h-16 w-16 shrink-0 items-center justify-center rounded-xl bg-[#202228] text-[#6d727e]"
          >
            <Icon name="music" size={22} />
          </div>
        {/if}

        <div data-tauri-drag-region class="min-w-0 flex-1 pt-0.5">
          <div data-tauri-drag-region class="truncate text-[14px] font-semibold text-[#eceef2]">
            {track?.name ?? "Spox"}
          </div>
          <div data-tauri-drag-region class="truncate text-[12px] text-[#9a9fa8]">
            {track ? track.artists.join(", ") : "Çalan parça yok"}
          </div>
          {#if track?.albumName}
            <div data-tauri-drag-region class="mt-0.5 truncate text-[10.5px] text-[#6d727e]">
              {track.albumName}
            </div>
          {/if}
        </div>

        <div class="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            onclick={cycleSizePreset}
            class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
            title={sizePresetTitle}
            aria-label={sizePresetTitle}
          >
            <Icon name="mini" size={12} />
          </button>
          <button
            type="button"
            onclick={togglePin}
            class="flex h-6 w-6 items-center justify-center rounded-lg transition-colors hover:bg-white/[0.08] {alwaysOnTop
              ? 'text-[#38d9e8]'
              : 'text-[#7c818d] hover:text-[#eceef2]'}"
            title={alwaysOnTop ? "Her zaman üstte (Açık)" : "Her zaman üstte (Kapalı)"}
            aria-label="Her zaman üstte"
          >
            <Icon name="pin" size={12} />
          </button>
          <button
            type="button"
            onclick={expandMain}
            class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
            title="Ana pencereyi aç"
            aria-label="Ana pencereyi aç"
          >
            <Icon name="maximize" size={12} />
          </button>
          <button
            type="button"
            onclick={closeMini}
            class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
            title="Kapat"
            aria-label="Kapat"
          >
            <Icon name="close" size={12} />
          </button>
        </div>
      </div>

      <!-- Seek bar with timestamps -->
      <div class="flex items-center gap-2">
        <span class="w-8 text-right text-[10px] tabular-nums text-[#7c818d]">
          {track ? formatTime(displayedProgress) : "0:00"}
        </span>
        <input
          type="range"
          min="0"
          max={track?.durationMs ?? 100}
          value={track ? displayedProgress : 0}
          disabled={!track}
          style="--progress: {progressPct}%;"
          onpointerdown={(e) => {
            isSeeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          oninput={(e) => {
            isSeeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          onchange={(e) => {
            const targetMs = Number((e.currentTarget as HTMLInputElement).value);
            seekDraftMs = targetMs;
            void spotifyStore.seekTo(targetMs);
            isSeeking = false;
          }}
          onpointercancel={() => (isSeeking = false)}
          class="spox-slider flex-1"
          aria-label="Parça konumu"
        />
        <span class="w-8 text-[10px] tabular-nums text-[#7c818d]">
          {track ? formatTime(track.durationMs) : "0:00"}
        </span>
      </div>

      <!-- Controls + Volume -->
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-1">
          {#if track && spotifyStore.isAuthenticated}
            <button
              type="button"
              onclick={() => spotifyStore.toggleLikeTrack(track)}
              class="flex h-7 w-7 items-center justify-center rounded-lg transition-all duration-150 hover:bg-white/[0.07] active:scale-90 {likedCurrent
                ? 'text-[#2ec26b]'
                : 'text-[#7d828e] hover:text-white'}"
              title={likedCurrent ? "Beğenilenlerden çıkar" : "Beğen"}
              aria-label="Beğen"
            >
              <Icon name={likedCurrent ? "heart-filled" : "heart"} size={13} />
            </button>
          {/if}

          <button
            type="button"
            disabled={!spotifyStore.isAuthenticated}
            onclick={() => spotifyStore.toggleShuffle()}
            class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors hover:bg-white/[0.07] disabled:opacity-35 {spotifyStore.shuffle
              ? 'text-[#2ec26b]'
              : 'text-[#7d828e] hover:text-white'}"
            aria-label="Karıştır"
          >
            <Icon name="shuffle" size={12} />
          </button>

          <button
            type="button"
            disabled={!spotifyStore.isAuthenticated}
            onclick={() => spotifyStore.previous()}
            class="flex h-7 w-7 items-center justify-center rounded-lg text-[#9a9fa8] hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
            aria-label="Önceki"
          >
            <Icon name="prev" size={13} />
          </button>

          <button
            type="button"
            disabled={!spotifyStore.isAuthenticated}
            onclick={() => spotifyStore.togglePlayPause()}
            class="flex h-8 w-8 items-center justify-center rounded-full bg-[#eceef2] text-[#111214] transition-all duration-150 hover:scale-[1.06] hover:bg-white active:scale-95 disabled:opacity-40"
            aria-label="Oynat / Duraklat"
          >
            <Icon name={playing ? "pause" : "play"} size={13} />
          </button>

          <button
            type="button"
            disabled={!spotifyStore.isAuthenticated}
            onclick={() => spotifyStore.next()}
            class="flex h-7 w-7 items-center justify-center rounded-lg text-[#9a9fa8] hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
            aria-label="Sonraki"
          >
            <Icon name="next" size={13} />
          </button>

          <button
            type="button"
            disabled={!spotifyStore.isAuthenticated}
            onclick={() => spotifyStore.cycleRepeat()}
            class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors hover:bg-white/[0.07] disabled:opacity-35 {spotifyStore.repeatMode !==
            'off'
              ? 'text-[#2ec26b]'
              : 'text-[#7d828e] hover:text-white'}"
            aria-label="Tekrarla"
          >
            <Icon name={spotifyStore.repeatMode === "track" ? "repeat-one" : "repeat"} size={12} />
          </button>
        </div>

        <div
          class="flex items-center gap-1.5"
          onwheel={(e) => {
            e.preventDefault();
            void spotifyStore.nudgeVolume(e.deltaY < 0 ? 5 : -5);
          }}
        >
          <button
            type="button"
            onclick={() => spotifyStore.toggleMute()}
            class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7d828e] hover:bg-white/[0.06] hover:text-white"
            aria-label="Sessize al"
          >
            <Icon name={spotifyStore.muted ? "volume-mute" : "volume"} size={13} />
          </button>
          <input
            type="range"
            min="0"
            max="100"
            value={displayedVolume}
            style="--progress: {displayedVolume}%;"
            onpointerdown={() => {
              isDraggingVolume = true;
              volumeDraft = displayedVolume;
            }}
            oninput={(e) => {
              const nextVol = Number((e.currentTarget as HTMLInputElement).value);
              isDraggingVolume = true;
              volumeDraft = nextVol;
              void spotifyStore.changeVolume(nextVol);
            }}
            onchange={(e) => {
              const nextVol = Number((e.currentTarget as HTMLInputElement).value);
              isDraggingVolume = false;
              void spotifyStore.changeVolume(nextVol);
            }}
            onpointerup={() => (isDraggingVolume = false)}
            onpointercancel={() => (isDraggingVolume = false)}
            class="spox-slider w-16"
            aria-label="Ses seviyesi"
          />
        </div>
      </div>
    </div>
  {:else}
    <!-- LARGE ALBUM CARD MODE (>= 255px height) -->
    <div class="flex min-h-0 flex-1 flex-col p-3.5">
      <!-- Top Drag Header -->
      <div data-tauri-drag-region class="mb-2.5 flex shrink-0 items-center justify-between">
        <div data-tauri-drag-region class="flex items-center gap-1.5">
          <img
            src="/spox-icon.png"
            alt="Spox"
            class="pointer-events-none h-4 w-4 rounded object-cover"
          />
          <span data-tauri-drag-region class="text-[11px] font-medium text-[#8e939f]">Spox Mini</span>
        </div>

        <div class="flex items-center gap-0.5">
          <button
            type="button"
            onclick={cycleSizePreset}
            class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
            title={sizePresetTitle}
            aria-label={sizePresetTitle}
          >
            <Icon name="mini" size={12} />
          </button>
          <button
            type="button"
            onclick={togglePin}
            class="flex h-6 w-6 items-center justify-center rounded-lg transition-colors hover:bg-white/[0.08] {alwaysOnTop
              ? 'text-[#38d9e8]'
              : 'text-[#7c818d] hover:text-[#eceef2]'}"
            title={alwaysOnTop ? "Her zaman üstte (Açık)" : "Her zaman üstte (Kapalı)"}
            aria-label="Her zaman üstte"
          >
            <Icon name="pin" size={12} />
          </button>
          <button
            type="button"
            onclick={expandMain}
            class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
            title="Ana pencereyi aç"
            aria-label="Ana pencereyi aç"
          >
            <Icon name="maximize" size={12} />
          </button>
          <button
            type="button"
            onclick={closeMini}
            class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7c818d] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
            title="Kapat"
            aria-label="Kapat"
          >
            <Icon name="close" size={12} />
          </button>
        </div>
      </div>

      <!-- Large Cover Art -->
      <div data-tauri-drag-region class="flex min-h-0 flex-1 items-center justify-center py-1">
        {#if track?.albumImageUrl}
          <img
            src={cachedCoverUrl(track.albumImageUrl)}
            alt={track.albumName}
            class="pointer-events-none aspect-square max-h-full max-w-full rounded-2xl bg-white/[0.05] object-cover shadow-[0_14px_36px_rgba(0,0,0,0.45)] ring-1 ring-white/[0.08]"
          />
        {:else}
          <div
            class="pointer-events-none flex aspect-square h-full max-h-48 items-center justify-center rounded-2xl bg-[#202228] text-[#6d727e] ring-1 ring-white/[0.06]"
          >
            <Icon name="music" size={38} />
          </div>
        {/if}
      </div>

      <!-- Track Meta + Like -->
      <div class="mt-3 flex shrink-0 items-center justify-between gap-2">
        <div class="min-w-0 flex-1">
          <div class="truncate text-[14.5px] font-semibold text-[#eceef2]">
            {track?.name ?? "Çalan parça yok"}
          </div>
          <div class="truncate text-[12px] text-[#8e939f]">
            {track ? track.artists.join(", ") : "Dinlemek için bir parça seç"}
          </div>
        </div>
        {#if track && spotifyStore.isAuthenticated}
          <button
            type="button"
            onclick={() => spotifyStore.toggleLikeTrack(track)}
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl transition-all duration-150 hover:bg-white/[0.07] active:scale-90 {likedCurrent
              ? 'text-[#2ec26b]'
              : 'text-[#7d828e] hover:text-white'}"
            title={likedCurrent ? "Beğenilenlerden çıkar" : "Beğen"}
            aria-label="Beğen"
          >
            <Icon name={likedCurrent ? "heart-filled" : "heart"} size={15} />
          </button>
        {/if}
      </div>

      <!-- Seek Bar -->
      <div class="mt-2.5 shrink-0">
        <input
          type="range"
          min="0"
          max={track?.durationMs ?? 100}
          value={track ? displayedProgress : 0}
          disabled={!track}
          style="--progress: {progressPct}%;"
          onpointerdown={(e) => {
            isSeeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          oninput={(e) => {
            isSeeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          onchange={(e) => {
            const targetMs = Number((e.currentTarget as HTMLInputElement).value);
            seekDraftMs = targetMs;
            void spotifyStore.seekTo(targetMs);
            isSeeking = false;
          }}
          onpointercancel={() => (isSeeking = false)}
          class="spox-slider block w-full"
          aria-label="Parça konumu"
        />
        <div class="mt-1 flex justify-between text-[10px] tabular-nums text-[#7c818d]">
          <span>{track ? formatTime(displayedProgress) : "0:00"}</span>
          <span>{track ? formatTime(track.durationMs) : "0:00"}</span>
        </div>
      </div>

      <!-- Transport Controls -->
      <div class="mt-1.5 flex shrink-0 items-center justify-center gap-2.5">
        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.toggleShuffle()}
          class="flex h-7 w-7 items-center justify-center rounded-full transition-colors hover:bg-white/[0.07] disabled:opacity-35 {spotifyStore.shuffle
            ? 'text-[#2ec26b]'
            : 'text-[#7d828e] hover:text-white'}"
          aria-label="Karıştır"
        >
          <Icon name="shuffle" size={13} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.previous()}
          class="flex h-8 w-8 items-center justify-center rounded-full text-[#b6bac4] hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
          aria-label="Önceki"
        >
          <Icon name="prev" size={15} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.togglePlayPause()}
          class="flex h-10 w-10 items-center justify-center rounded-full bg-[#eceef2] text-[#111214] shadow-md transition-all duration-150 hover:scale-[1.06] hover:bg-white active:scale-95 disabled:opacity-40"
          aria-label="Oynat / Duraklat"
        >
          <Icon name={playing ? "pause" : "play"} size={15} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.next()}
          class="flex h-8 w-8 items-center justify-center rounded-full text-[#b6bac4] hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
          aria-label="Sonraki"
        >
          <Icon name="next" size={15} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.cycleRepeat()}
          class="flex h-7 w-7 items-center justify-center rounded-full transition-colors hover:bg-white/[0.07] disabled:opacity-35 {spotifyStore.repeatMode !==
          'off'
            ? 'text-[#2ec26b]'
            : 'text-[#7d828e] hover:text-white'}"
          aria-label="Tekrarla"
        >
          <Icon name={spotifyStore.repeatMode === "track" ? "repeat-one" : "repeat"} size={13} />
        </button>
      </div>

      <!-- Volume Bar -->
      <div
        class="mt-2.5 flex shrink-0 items-center gap-2 px-2"
        onwheel={(e) => {
          e.preventDefault();
          void spotifyStore.nudgeVolume(e.deltaY < 0 ? 5 : -5);
        }}
      >
        <button
          type="button"
          onclick={() => spotifyStore.toggleMute()}
          class="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg text-[#7d828e] hover:bg-white/[0.06] hover:text-white"
          aria-label="Sessize al"
        >
          <Icon name={spotifyStore.muted ? "volume-mute" : "volume"} size={13} />
        </button>
        <input
          type="range"
          min="0"
          max="100"
          value={displayedVolume}
          style="--progress: {displayedVolume}%;"
          onpointerdown={() => {
            isDraggingVolume = true;
            volumeDraft = displayedVolume;
          }}
          oninput={(e) => {
            const nextVol = Number((e.currentTarget as HTMLInputElement).value);
            isDraggingVolume = true;
            volumeDraft = nextVol;
            void spotifyStore.changeVolume(nextVol);
          }}
          onchange={(e) => {
            const nextVol = Number((e.currentTarget as HTMLInputElement).value);
            isDraggingVolume = false;
            void spotifyStore.changeVolume(nextVol);
          }}
          onpointerup={() => (isDraggingVolume = false)}
          onpointercancel={() => (isDraggingVolume = false)}
          class="spox-slider flex-1"
          aria-label="Ses seviyesi"
        />
      </div>
    </div>
  {/if}
</div>
