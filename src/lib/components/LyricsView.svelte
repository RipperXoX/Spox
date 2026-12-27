<script lang="ts">
  import { untrack } from "svelte";
  import { cachedCoverUrl, getLyrics, type LyricsResult } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { appState } from "../stores/app.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import AudioFlowBackground from "./AudioFlowBackground.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";

  let loading = $state(false);
  let lyrics = $state<LyricsResult | null>(null);
  let lastTrackUri = $state<string | null>(null);
  let errorText = $state<string | null>(null);
  let lineEls = $state<(HTMLButtonElement | null)[]>([]);
  let lyricsSeq = 0;
  let userScrollPausedUntil = 0;
  // Only two lines before and after the sung one are shown, except while the user looks through the text.
  let browsing = $state(false);
  let browsingTimer: ReturnType<typeof setTimeout> | null = null;
  let syncOffsetMs = $state(0);
  let ecoOverride = $state(false);

  const ecoPaused = $derived(appState.ecoMode && appState.ecoMinimalPanels && !ecoOverride);

  $effect(() => {
    if (!appState.ecoMode) ecoOverride = false;
  });

  async function copyLyricsText() {
    if (!lyrics) return;
    const text =
      lyrics.synced.length > 0
        ? lyrics.synced.map((l) => l.text).filter(Boolean).join("\n")
        : (lyrics.plain ?? "");
    if (!text.trim()) return;
    try {
      await navigator.clipboard.writeText(text);
      spotifyStore.showToast("Şarkı sözleri kopyalandı");
    } catch {
      spotifyStore.showToast("Sözler kopyalanamadı");
    }
  }

  const track = $derived(spotifyStore.playback?.track ?? null);
  const progressMs = $derived(spotifyStore.playback?.progressMs ?? 0);

  const activeLineIndex = $derived.by(() => {
    if (!lyrics || lyrics.synced.length === 0) return -1;
    let idx = -1;
    for (let i = 0; i < lyrics.synced.length; i++) {
      if (lyrics.synced[i].timeMs <= progressMs + 180 + syncOffsetMs) {
        idx = i;
      } else {
        break;
      }
    }
    return idx;
  });

  $effect(() => {
    const current = track;
    if (ecoPaused || !current) {
      untrack(() => {
        if (!current) {
          lyricsSeq += 1;
          lastTrackUri = null;
          lyrics = null;
          errorText = null;
        }
        loading = false;
      });
      return;
    }
    const uri = current.uri;
    untrack(() => {
      if (uri === lastTrackUri) return;
      lastTrackUri = uri;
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
  });

  $effect(() => {
    const idx = activeLineIndex;
    if (idx < 0) return;
    if (performance.now() < userScrollPausedUntil) return;
    const el = lineEls[idx];
    if (el) {
      el.scrollIntoView({ behavior: appState.ecoMode ? "auto" : "smooth", block: "center" });
    }
  });

  function pauseAutoScrollBriefly() {
    userScrollPausedUntil = performance.now() + 4000;
    browsing = true;
    if (browsingTimer) clearTimeout(browsingTimer);
    browsingTimer = setTimeout(() => (browsing = false), 4000);
  }

  function lineOpacity(idx: number): number {
    if (idx === activeLineIndex) return 1;
    if (browsing) return 0.55;
    const distance = idx - Math.max(activeLineIndex, 0);
    return { [-2]: 0.22, [-1]: 0.4, 0: 0.55, 1: 0.55, 2: 0.32 }[distance] ?? 0;
  }

  function handleSeekLine(timeMs: number) {
    userScrollPausedUntil = 0;
    browsing = false;
    void spotifyStore.seekTo(timeMs);
  }
</script>

<!-- Reaches the top of the page only when no banner is above it. -->
<div class="relative -mx-7 -mb-6 flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl [.spox-view-enter:first-child>&]:-mt-6">
  <AudioFlowBackground enabled={appState.lyricsVisualizerEnabled} />

  <!-- Top Track Header -->
  <div class="@container relative z-10 flex shrink-0 items-center justify-between gap-4 border-b border-white/[0.06] px-7 py-4">
    {#if track}
      <div class="flex min-w-0 items-center gap-3.5">
        {#if track.albumImageUrl}
          <button
            type="button"
            onclick={() => {
              if (track.albumUri) {
                tabsStore.openAlbumTab({ uri: track.albumUri, name: track.albumName });
              }
            }}
            class="shrink-0 overflow-hidden rounded-xl shadow-md transition-transform hover:scale-[1.03]"
            title="Albüme git"
          >
            <img
              src={cachedCoverUrl(track.albumImageUrl, 48)}
              alt={track.albumName}
              class="h-12 w-12 object-cover"
            />
          </button>
        {/if}
        <div class="min-w-0">
          <h1 class="truncate text-lg font-semibold tracking-tight text-[#eceef2]" title={track.name}>{track.name}</h1>
          <div class="mt-0.5 flex items-center gap-1.5 text-xs text-[#a2a7b2]">
            {#if track.artistUris?.[0]}
              <button
                type="button"
                onclick={() => {
                  const uri = track.artistUris?.[0];
                  if (uri) tabsStore.openArtistTab({ uri, name: track.artists[0] ?? "Sanatçı" });
                }}
                class="truncate hover:text-[#eceef2] hover:underline"
              >
                {track.artists.join(", ")}
              </button>
            {:else}
              <span class="truncate">{track.artists.join(", ")}</span>
            {/if}
            {#if track.albumName}
              <span class="opacity-40">•</span>
              {#if track.albumUri}
                <button
                  type="button"
                  onclick={() =>
                    tabsStore.openAlbumTab({ uri: track.albumUri!, name: track.albumName })}
                  class="truncate hover:text-[#eceef2] hover:underline"
                >
                  {track.albumName}
                </button>
              {:else}
                <span class="truncate">{track.albumName}</span>
              {/if}
            {/if}
          </div>
        </div>
      </div>
    {:else}
      <div class="text-sm font-medium text-[#eceef2]">Şarkı Sözleri</div>
    {/if}

    <div class="flex shrink-0 items-center gap-1.5">
      {#if track && spotifyStore.isAuthenticated}
        {@const likedTrack = spotifyStore.isTrackLiked(track.id)}
        {@const downloadedTrack = spotifyStore.isTrackDownloaded(track.id)}
        {@const downloadingTrack = spotifyStore.isTrackDownloading(track.id)}
        <button
          type="button"
          onclick={() => spotifyStore.toggleLikeTrack(track)}
          class="flex h-8 w-8 items-center justify-center rounded-xl transition-all duration-150 hover:bg-white/[0.1] active:scale-90 {likedTrack
            ? 'bg-white/[0.08] text-[#2ec26b]'
            : 'bg-white/[0.04] text-[#989da8] hover:text-white'}"
          title={likedTrack ? "Beğenilenlerden çıkar" : "Beğen"}
          aria-label="Beğen"
        >
          <Icon name={likedTrack ? "heart-filled" : "heart"} size={14} />
        </button>
        <button
          type="button"
          disabled={downloadingTrack}
          onclick={() => void spotifyStore.downloadTrack(track)}
          class="flex h-8 w-8 items-center justify-center rounded-xl transition-all duration-150 hover:bg-white/[0.1] active:scale-90 disabled:opacity-50 {downloadedTrack
            ? 'bg-[#38d9e8]/15 text-[#5eead4]'
            : 'bg-white/[0.04] text-[#989da8] hover:text-white'}"
          title={downloadingTrack ? "İndiriliyor..." : downloadedTrack ? "İndirildi (Çevrimdışı)" : "İndir"}
          aria-label="Parçayı indir"
        >
          <Icon name={downloadedTrack ? "check" : "download"} size={14} />
        </button>
        <AddToPlaylistMenu
          {track}
          position="down"
          triggerClass="flex h-8 w-8 items-center justify-center rounded-xl bg-white/[0.04] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
        />
      {/if}
      {#if lyrics && (lyrics.synced.length > 0 || lyrics.plain)}
        {#if lyrics.synced.length > 0}
          <div class="hidden items-center gap-0.5 rounded-xl bg-white/[0.04] px-1.5 py-1 text-[11px] text-[#989da8] @xl:flex" title="Senkron zaman kaydırma">
            <button
              type="button"
              onclick={() => (syncOffsetMs -= 500)}
              class="rounded px-1.5 py-0.5 hover:bg-white/[0.08] hover:text-white"
            >
              -0.5s
            </button>
            <button
              type="button"
              onclick={() => (syncOffsetMs = 0)}
              class="px-1 tabular-nums text-[10.5px] text-[#c5c9d2]"
              title="Sıfırla"
            >
              {syncOffsetMs === 0 ? "0s" : `${syncOffsetMs > 0 ? "+" : ""}${(syncOffsetMs / 1000).toFixed(1)}s`}
            </button>
            <button
              type="button"
              onclick={() => (syncOffsetMs += 500)}
              class="rounded px-1.5 py-0.5 hover:bg-white/[0.08] hover:text-white"
            >
              +0.5s
            </button>
          </div>
        {/if}
        <button
          type="button"
          onclick={() => void copyLyricsText()}
          class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-white/[0.04] px-2.5 text-xs text-[#989da8] transition-colors hover:bg-white/[0.08] hover:text-white"
          title="Şarkı sözlerini panoya kopyala"
        >
          <Icon name="link" size={13} />
          <span class="hidden @5xl:inline">Kopyala</span>
        </button>
      {/if}
      <button
        type="button"
        onclick={() => appState.toggleLyricsVisualizer()}
        class="inline-flex h-8 items-center gap-1.5 rounded-xl px-3 text-xs transition-colors {appState.lyricsVisualizerEnabled && !appState.ecoMode
          ? 'bg-white/[0.12] text-[#eceef2]'
          : 'bg-white/[0.04] text-[#8e939f] hover:bg-white/[0.08] hover:text-[#eceef2]'}"
        title="Albüm rengi temasını aç/kapat"
      >
        <Icon name="disc" size={14} />
        <span class="hidden @5xl:inline">Albüm Teması</span>
      </button>

      <button
        type="button"
        onclick={() => {
          appState.rightPaneMode = "info";
          tabsStore.openNowPlayingSplit();
        }}
        class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        title="Sağ panelde albüm ve parça bilgisini aç"
      >
        <Icon name="info" size={14} />
        <span class="hidden @5xl:inline">Albüm Bilgisi</span>
      </button>

      <button
        type="button"
        onclick={() => tabsStore.toggleLyricsMain()}
        class="flex h-8 w-8 items-center justify-center rounded-xl bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
        title="Sözler görünümünden çık"
        aria-label="Kapat"
      >
        <Icon name="close" size={14} />
      </button>
    </div>
  </div>

  <!-- Main Large Lyrics Stage -->
  <div
    role="region"
    aria-label="Şarkı sözleri"
    class="no-scrollbar spox-lyrics-mask relative z-10 flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto px-8 py-10 sm:px-14"
    onwheel={pauseAutoScrollBriefly}
    ontouchstart={pauseAutoScrollBriefly}
  >
    {#if ecoPaused}
      <div class="my-auto flex flex-col items-center justify-center gap-3 text-center">
        <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-[#38d9e8]/12 text-[#38d9e8]">
          <Icon name="leaf" size={24} />
        </div>
        <div class="text-base font-medium text-[#eceef2]">Sade Eco Modunda Sözler Duraklatıldı</div>
        <p class="max-w-sm text-xs leading-relaxed text-[#8e939f]">
          RAM ve ağ kullanımını minimumda tutmak için şarkı sözleri otomatik yüklenmiyor.
        </p>
        <button
          type="button"
          onclick={() => (ecoOverride = true)}
          class="mt-1 rounded-xl bg-[#38d9e8]/15 px-4 py-2 text-xs font-medium text-[#38d9e8] transition-colors hover:bg-[#38d9e8]/25"
        >
          Yine de Yükle
        </button>
      </div>
    {:else if !track}
      <div class="my-auto flex flex-col items-center justify-center gap-3 text-center">
        <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-white/[0.06] text-[#8e939f]">
          <Icon name="lyrics" size={24} />
        </div>
        <div class="text-base font-medium text-[#eceef2]">Şu an çalan parça yok</div>
        <p class="max-w-sm text-xs leading-relaxed text-[#8e939f]">
          Bir parça çalmaya başladığında senkronize şarkı sözleri ve şarkıyla uyumlu ses akışı burada büyük ekranda görünür.
        </p>
      </div>
    {:else if loading}
      <div class="my-auto flex flex-col items-center justify-center gap-2 text-sm text-[#a2a7b2]">
        <span>Şarkı sözleri yükleniyor...</span>
      </div>
    {:else if errorText}
      <div class="my-auto mx-auto max-w-md rounded-2xl bg-white/[0.04] p-5 text-center text-xs text-[#a2a7b2]">
        Sözler alınamadı: {errorText}
      </div>
    {:else if !lyrics || !lyrics.found}
      <div class="my-auto flex flex-col items-center justify-center gap-2 text-center">
        <div class="text-lg font-medium text-[#eceef2]">{track.name}</div>
        <p class="text-xs text-[#989da8]">Bu parça için LRCLIB üzerinde şarkı sözü bulunamadı.</p>
      </div>
    {:else if lyrics.instrumental}
      <div class="my-auto flex flex-col items-center justify-center gap-3 text-center">
        <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-white/[0.06] text-[#eceef2]">
          <Icon name="music" size={24} />
        </div>
        <div class="text-xl font-semibold text-[#eceef2]">{track.name}</div>
        <p class="text-sm text-[#a2a7b2]">Enstrümantal parça — ritmin tadını çıkar</p>
      </div>
    {:else if lyrics.synced.length > 0}
      <div class="mx-auto w-full max-w-3xl py-[28vh]">
        {#each lyrics.synced as line, idx (line.timeMs + ":" + idx)}
          {@const isCurrent = idx === activeLineIndex}
          {@const opacity = lineOpacity(idx)}
          <button
            type="button"
            bind:this={lineEls[idx]}
            style:--line-opacity={opacity}
            onclick={() => handleSeekLine(line.timeMs)}
            class="block w-full origin-left rounded-2xl px-3 py-2 text-left text-2xl font-semibold leading-[1.3] tracking-tight text-white opacity-(--line-opacity) transition-all duration-500 ease-out hover:opacity-80 focus-visible:opacity-80 sm:text-[28px] lg:text-[32px] {isCurrent
              ? 'scale-[1.05] hover:opacity-100'
              : opacity === 0
                ? 'pointer-events-none scale-[0.86]'
                : 'scale-[0.86]'}"
          >
            {line.text || "···"}
          </button>
        {/each}
      </div>
    {:else if lyrics.plain}
      <div class="mx-auto w-full max-w-2xl whitespace-pre-line py-8 text-xl font-medium leading-relaxed text-[#d8dce3]">
        {lyrics.plain}
      </div>
    {/if}
  </div>
</div>
