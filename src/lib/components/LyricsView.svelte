<script lang="ts">
  import { errorMessage } from "../errorMessage";
  import { t } from "../i18n";
  import { untrack } from "svelte";
  import { cachedCoverUrl, getLyrics, type LyricsResult, type TrackItem } from "../ipc/commands";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import AudioFlowBackground from "./AudioFlowBackground.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";
  import LyricsCardModal from "./LyricsCardModal.svelte";
  import SongWaves from "./SongWaves.svelte";
  import SungLine from "./SungLine.svelte";
  import { lyricShift, setLyricShift } from "../lyricShift.svelte";
  import { followLines } from "../sungLine.svelte";

  /** Under the full screen player, which has waves of its own. */
  let { covered = false }: { covered?: boolean } = $props();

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
      spotifyStore.showToast(t("Şarkı sözleri kopyalandı"));
    } catch {
      spotifyStore.showToast(t("Sözler kopyalanamadı"));
    }
  }

  const track = $derived(spotifyStore.playback?.track ?? null);
  /** What the card is made of. It stays when the next song starts. */
  let card = $state.raw<{ track: TrackItem; lines: string[]; startAt: number } | null>(null);

  function openCard() {
    if (!track || !lyrics) return;
    const all = lyrics.synced.length > 0 ? lyrics.synced.map((l) => l.text) : (lyrics.plain ?? "").split("\n");
    const isText = (line: string) => /[\p{L}\p{N}]/u.test(line);
    const lines = all.map((line) => line.trim()).filter(isText);
    if (lines.length === 0) return;
    const before = all.slice(0, Math.max(0, activeLineIndex)).filter(isText).length;
    card = { track, lines, startAt: before };
  }
  const progressMs = $derived(spotifyStore.playback?.progressMs ?? 0);
  const syncOffsetMs = $derived(lyricShift(track?.uri));

  function shiftLyrics(ms: number) {
    if (track) setLyricShift(track.uri, ms);
  }

  const sung = followLines(() => ({
    lines: lyrics?.synced,
    progressMs: progressMs + syncOffsetMs,
    playing: Boolean(spotifyStore.playback?.isPlaying),
  }));
  const activeLineIndex = $derived(sung.index);
  const wordless = $derived(
    Boolean(track && lyrics && !ecoPaused && !loading && !errorText && lyrics.synced.length === 0 && !lyrics.plain)
  );
  const waves = $derived(wordless && appState.showsSongWaves);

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
  });

  $effect(() => {
    const idx = activeLineIndex;
    if (idx < 0) return;
    if (performance.now() < userScrollPausedUntil) return;
    const el = lineEls[idx];
    if (el) {
      el.scrollIntoView({ behavior: appState.calm ? "auto" : "smooth", block: "center" });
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
    void spotifyStore.seekTo(Math.max(0, timeMs - syncOffsetMs));
  }
</script>

<!-- Reaches the top of the page only when no banner is above it. -->
<div class="spox-to-edge relative -mx-7 -mb-6 flex min-h-0 flex-1 flex-col overflow-clip rounded-2xl [.spox-view-enter:first-child>&]:-mt-6">
  <AudioFlowBackground enabled={appState.lyricsVisualizerEnabled} />
  {#if waves && !covered}
    <div class="spox-view-enter absolute inset-0"><SongWaves /></div>
  {/if}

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
            title={t("Albüme git")}
          >
            <img
              src={cachedCoverUrl(track.albumImageUrl, 48)}
              alt={track.albumName}
              class="h-12 w-12 object-cover"
            />
          </button>
        {/if}
        <div class="min-w-0">
          <h1 dir="auto" class="truncate text-lg font-semibold tracking-tight text-ink" title={track.name}>{track.name}</h1>
          <div class="mt-0.5 flex items-center gap-1.5 text-xs text-mid">
            {#if track.artistUris?.[0]}
              <button
                type="button"
                onclick={() => {
                  const uri = track.artistUris?.[0];
                  if (uri) tabsStore.openArtistTab({ uri, name: track.artists[0] ?? t("Sanatçı") });
                }}
                dir="auto"
                class="truncate hover:text-ink hover:underline"
              >
                {track.artists.join(", ")}
              </button>
            {:else}
              <span dir="auto" class="truncate">{track.artists.join(", ")}</span>
            {/if}
            {#if track.albumName}
              <span class="opacity-40">•</span>
              {#if track.albumUri}
                <button
                  type="button"
                  onclick={() =>
                    tabsStore.openAlbumTab({ uri: track.albumUri!, name: track.albumName })}
                  dir="auto"
                  class="truncate hover:text-ink hover:underline"
                >
                  {track.albumName}
                </button>
              {:else}
                <span dir="auto" class="truncate">{track.albumName}</span>
              {/if}
            {/if}
          </div>
        </div>
      </div>
    {:else}
      <div class="text-sm font-medium text-ink">{t("Şarkı Sözleri")}</div>
    {/if}

    <div class="flex shrink-0 items-center gap-1.5">
      {#if track && spotifyStore.isAuthenticated}
        {@const likedTrack = spotifyStore.isTrackLiked(track.id)}
        {@const downloadedTrack = downloadsStore.isTrackDownloaded(track.id)}
        {@const downloadingTrack = downloadsStore.isTrackDownloading(track.id)}
        <button
          type="button"
          onclick={() => spotifyStore.toggleLikeTrack(track)}
          class="flex h-8 w-8 items-center justify-center rounded-xl transition-all duration-150 hover:bg-white/[0.1] active:scale-90 {likedTrack
            ? 'bg-white/[0.08] text-ok'
            : 'bg-white/[0.04] text-mid hover:text-white'}"
          title={likedTrack ? t("Beğenilenlerden çıkar") : t("Beğen")}
          aria-label={t("Beğen")}
        >
          <Icon name={likedTrack ? "heart-filled" : "heart"} size={14} />
        </button>
        <button
          type="button"
          disabled={downloadingTrack}
          onclick={() => void downloadsStore.downloadTrack(track)}
          class="flex h-8 w-8 items-center justify-center rounded-xl transition-all duration-150 hover:bg-white/[0.1] active:scale-90 disabled:opacity-50 {downloadedTrack
            ? 'bg-accent/15 text-accent-soft'
            : 'bg-white/[0.04] text-mid hover:text-white'}"
          title={downloadingTrack ? t("İndiriliyor...") : downloadedTrack ? t("İndirildi (Çevrimdışı)") : t("İndir")}
          aria-label={t("Parçayı indir")}
        >
          <Icon name={downloadedTrack ? "check" : "download"} size={14} />
        </button>
        <AddToPlaylistMenu
          tracks={[track]}
          position="down"
          triggerClass="flex h-8 w-8 items-center justify-center rounded-xl bg-white/[0.04] text-mid transition-colors hover:bg-white/[0.1] hover:text-white"
        />
      {/if}
      {#if lyrics && (lyrics.synced.length > 0 || lyrics.plain)}
        {#if lyrics.synced.length > 0}
          <div class="hidden items-center gap-0.5 rounded-xl bg-white/[0.04] px-1.5 py-1 text-[11px] text-mid @xl:flex" title={t("Sözler şarkıya uymuyorsa kaydır. Bu şarkı için hatırlanır.")}>
            <button
              type="button"
              onclick={() => shiftLyrics(syncOffsetMs - 500)}
              class="rounded px-1.5 py-0.5 hover:bg-white/[0.08] hover:text-white"
            >
              -0.5s
            </button>
            <button
              type="button"
              onclick={() => shiftLyrics(0)}
              class="px-1 tabular-nums text-[10.5px] text-dim"
              title={t("Sıfırla")}
            >
              {syncOffsetMs === 0 ? "0s" : `${syncOffsetMs > 0 ? "+" : ""}${(syncOffsetMs / 1000).toFixed(1)}s`}
            </button>
            <button
              type="button"
              onclick={() => shiftLyrics(syncOffsetMs + 500)}
              class="rounded px-1.5 py-0.5 hover:bg-white/[0.08] hover:text-white"
            >
              +0.5s
            </button>
          </div>
        {/if}
        <button
          type="button"
          onclick={() => void copyLyricsText()}
          class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-white/[0.04] px-2.5 text-xs text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
          title={t("Şarkı sözlerini panoya kopyala")}
        >
          <Icon name="link" size={13} />
          <span class="hidden @5xl:inline">{t("Kopyala")}</span>
        </button>
        <button
          type="button"
          onclick={openCard}
          class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-white/[0.04] px-2.5 text-xs text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
          title={t("Seçtiğin satırlardan paylaşılacak bir görsel hazırla")}
          aria-label={t("Söz Kartı")}
        >
          <Icon name="image" size={13} />
          <span class="hidden @5xl:inline">{t("Söz Kartı")}</span>
        </button>
      {/if}
      {#if wordless && !appState.calm}
        <button
          type="button"
          aria-pressed={appState.songWavesEnabled}
          onclick={() => appState.toggleSongWaves()}
          class="inline-flex h-8 items-center gap-1.5 rounded-xl px-3 text-xs transition-colors {appState.songWavesEnabled
            ? 'bg-white/[0.12] text-ink'
            : 'bg-white/[0.04] text-mid hover:bg-white/[0.08] hover:text-ink'}"
          title={t("Dalga animasyonunu aç/kapat")}
          aria-label={t("Dalga animasyonunu aç/kapat")}
        >
          <Icon name="waves" size={14} />
          <span class="hidden @5xl:inline">{t("Animasyon")}</span>
        </button>
      {/if}
      <button
        type="button"
        onclick={() => appState.toggleLyricsVisualizer()}
        class="inline-flex h-8 items-center gap-1.5 rounded-xl px-3 text-xs transition-colors {appState.lyricsVisualizerEnabled && !appState.calm
          ? 'bg-white/[0.12] text-ink'
          : 'bg-white/[0.04] text-mid hover:bg-white/[0.08] hover:text-ink'}"
        title={t("Albüm rengi temasını aç/kapat")}
      >
        <Icon name="disc" size={14} />
        <span class="hidden @5xl:inline">{t("Albüm Teması")}</span>
      </button>

      <button
        type="button"
        onclick={() => {
          look.show("info");
        }}
        class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        title={t("Sağ panelde albüm ve parça bilgisini aç")}
      >
        <Icon name="info" size={14} />
        <span class="hidden @5xl:inline">{t("Albüm Bilgisi")}</span>
      </button>

      <button
        type="button"
        onclick={() => tabsStore.toggleLyricsMain()}
        class="flex h-8 w-8 items-center justify-center rounded-xl bg-white/[0.05] text-mid transition-colors hover:bg-white/[0.1] hover:text-white"
        title={t("Sözler görünümünden çık")}
        aria-label={t("Kapat")}
      >
        <Icon name="close" size={14} />
      </button>
    </div>
  </div>

  <!-- Main Large Lyrics Stage -->
  <div
    role="region"
    aria-label={t("Şarkı sözleri")}
    class="no-scrollbar spox-lyrics-mask relative z-10 flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto px-8 py-10 sm:px-14"
    onwheel={pauseAutoScrollBriefly}
    ontouchstart={pauseAutoScrollBriefly}
  >
    {#if ecoPaused}
      <div class="my-auto flex flex-col items-center justify-center gap-3 text-center">
        <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-accent/12 text-accent">
          <Icon name="leaf" size={24} />
        </div>
        <div class="text-base font-medium text-ink">{t("Sade Eco Modunda Sözler Duraklatıldı")}</div>
        <p class="max-w-sm text-xs leading-relaxed text-mid">
          {t("RAM ve ağ kullanımını minimumda tutmak için şarkı sözleri otomatik yüklenmiyor.")}
        </p>
        <button
          type="button"
          onclick={() => (ecoOverride = true)}
          class="mt-1 rounded-xl bg-accent/15 px-4 py-2 text-xs font-medium text-accent transition-colors hover:bg-accent/25"
        >
          {t("Yine de Yükle")}
        </button>
      </div>
    {:else if !track}
      <div class="my-auto flex flex-col items-center justify-center gap-3 text-center">
        <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-white/[0.06] text-mid">
          <Icon name="lyrics" size={24} />
        </div>
        <div class="text-base font-medium text-ink">{t("Şu an çalan parça yok")}</div>
        <p class="max-w-sm text-xs leading-relaxed text-mid">
          {t("Bir parça çalmaya başladığında senkronize şarkı sözleri ve şarkıyla uyumlu ses akışı burada büyük ekranda görünür.")}
        </p>
      </div>
    {:else if loading}
      <div class="my-auto flex flex-col items-center justify-center gap-2 text-sm text-mid">
        <span>{t("Şarkı sözleri yükleniyor...")}</span>
      </div>
    {:else if errorText}
      <div class="my-auto mx-auto max-w-md rounded-2xl bg-white/[0.04] p-5 text-center text-xs text-mid">
        {t("Sözler alınamadı: {0}", errorText)}
      </div>
    {:else if waves}
      <!-- The name is in the header. The waves have the room. -->
      <p class="mt-auto text-center text-sm text-mid">
        {lyrics?.instrumental ? t("Enstrümantal parça") : t("Bu parçanın sözleri bulunamadı.")}
      </p>
    {:else if !lyrics || !lyrics.found}
      <div class="my-auto flex flex-col items-center justify-center gap-2 text-center">
        <div class="text-lg font-medium text-ink">{track.name}</div>
        <p class="text-xs text-mid">{t("Bu parça için LRCLIB üzerinde şarkı sözü bulunamadı.")}</p>
      </div>
    {:else if lyrics.instrumental}
      <div class="my-auto flex flex-col items-center justify-center gap-3 text-center">
        <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-white/[0.06] text-ink">
          <Icon name="music" size={24} />
        </div>
        <div class="text-xl font-semibold text-ink">{track.name}</div>
        <p class="text-sm text-mid">{t("Enstrümantal parça — ritmin tadını çıkar")}</p>
      </div>
    {:else if lyrics.synced.length > 0}
      <div class="@container mx-auto w-full max-w-4xl py-[28vh]">
        {#each lyrics.synced as line, idx (line.timeMs + ":" + idx)}
          {@const isCurrent = idx === activeLineIndex}
          {@const opacity = lineOpacity(idx)}
          <button
            type="button"
            bind:this={lineEls[idx]}
            style:--line-opacity={opacity}
            onclick={() => handleSeekLine(line.timeMs)}
            dir="auto"
            class="spox-big-lyric block w-full rounded-2xl px-3 py-2 text-start text-[clamp(26px,5.4cqi,42px)] font-semibold leading-[1.3] tracking-tight text-white opacity-(--line-opacity) transition-all duration-500 ease-out hover:opacity-80 focus-visible:opacity-80 {isCurrent
              ? 'hover:opacity-100'
              : opacity === 0
                ? 'pointer-events-none scale-[0.88]'
                : 'scale-[0.88]'}"
          >
            <SungLine
              {line}
              active={isCurrent}
              progressMs={progressMs + syncOffsetMs}
              playing={Boolean(spotifyStore.playback?.isPlaying)}
              nextMs={lyrics.synced[idx + 1]?.timeMs}
            />
          </button>
        {/each}
      </div>
    {:else if lyrics.plain}
      <div class="mx-auto w-full max-w-2xl whitespace-pre-line py-8 text-xl font-medium leading-relaxed text-soft">
        {lyrics.plain}
      </div>
    {/if}
  </div>
</div>

{#if card}
  <LyricsCardModal {...card} onClose={() => (card = null)} />
{/if}
