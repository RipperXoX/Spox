<script lang="ts">
  import { errorMessage } from "../errorMessage";
  import { t } from "../i18n";
  import { untrack } from "svelte";
  import { getLyrics, type LyricsResult, type TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { sight } from "../sight.svelte";
  import { appState } from "../stores/app.svelte";
  import AudioFlowBackground from "./AudioFlowBackground.svelte";
  import Icon from "./Icon.svelte";
  import LyricsCardModal from "./LyricsCardModal.svelte";
  import SongWaves from "./SongWaves.svelte";
  import SungLine from "./SungLine.svelte";
  import { lyricShift, setLyricShift } from "../lyricShift.svelte";
  import { followLines } from "../sungLine.svelte";
  import { carryPart } from "../partDrag.svelte";
  import { look } from "../stores/look.svelte";
  import PartMenu from "./PartMenu.svelte";

  /** Under the full screen player, which has waves of its own. */
  /** `panel`: next to the page, and not the page itself. */
  let { covered = false, panel = false }: { covered?: boolean; panel?: boolean } = $props();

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

  let stageWidth = $state(0);
  let stageHeight = $state(0);
  /// In a low and wide place long lines would hang on one side, so they stand in the middle like
  /// the subtitles of a film.
  const wide = $derived(stageHeight > 0 && stageHeight < 520 && stageWidth > 560);
  /// Large enough to fill the width, but with room for the lines before and after.
  const fontSize = $derived(`clamp(18px, min(5.4cqi, ${Math.round(stageHeight * 0.075) || 42}px), 42px)`);

  let centeredIn = "";
  $effect(() => {
    // Before the first line is sung, it already waits in the middle.
    const el = lineEls[Math.max(0, activeLineIndex)];
    const size = `${stageWidth}x${stageHeight}`;
    if (!el || stageHeight === 0) return;
    if (performance.now() < userScrollPausedUntil) return;
    // In another size of the panel the line is somewhere else at once, there is nothing to follow.
    const resized = size !== centeredIn;
    centeredIn = size;
    el.scrollIntoView({ behavior: resized || appState.calm || sight.hidden ? "auto" : "smooth", block: "center" });
  });

  function pauseAutoScrollBriefly() {
    userScrollPausedUntil = performance.now() + 4000;
    browsing = true;
    if (browsingTimer) clearTimeout(browsingTimer);
    browsingTimer = setTimeout(() => (browsing = false), 4000);
  }

  /// Shows the tools for a moment, like those of a film.
  let awake = $state(false);
  let overTools = $state(false);
  let sleepTimer: ReturnType<typeof setTimeout> | undefined;
  function wake() {
    awake = true;
    clearTimeout(sleepTimer);
    sleepTimer = setTimeout(() => (awake = false), 1800);
  }
  function hideTools() {
    clearTimeout(sleepTimer);
    awake = false;
    overTools = false;
  }
  $effect(() => hideTools);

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
<div
  role="presentation"
  onpointermove={wake}
  onpointerleave={hideTools}
  onpointerdown={wake}
  class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-clip rounded-2xl {panel
    ? ''
    : 'spox-to-edge -mx-7 -mb-6 [.spox-view-enter:first-child>&]:-mt-6'}">
  <AudioFlowBackground enabled={appState.lyricsVisualizerEnabled} />
  {#if waves && !covered}
    <div class="spox-view-enter absolute inset-0"><SongWaves /></div>
  {/if}

  <!-- What plays stands in the player. Only what is about the lyrics is here, and only while the
       mouse moves, so that nothing but the lyrics is left to look at. -->
  <div
    role="toolbar"
    aria-label={t("Şarkı sözleri")}
    tabindex="-1"
    onpointerenter={() => (overTools = true)}
    onpointerleave={() => (overTools = false)}
    class="absolute end-4 top-4 z-20 flex items-center gap-1 rounded-2xl bg-raised p-1 shadow-lg ring-1 ring-white/[0.08] transition-opacity duration-300 has-focus-visible:pointer-events-auto has-focus-visible:opacity-100 has-[[aria-expanded=true]]:opacity-100 {awake || overTools
      ? 'opacity-100'
      : 'pointer-events-none opacity-0'}"
  >
    {#if lyrics && (lyrics.synced.length > 0 || lyrics.plain)}
      {#if lyrics.synced.length > 0}
        <div class="flex items-center gap-0.5 px-1.5 py-1 text-[11px] text-mid" title={t("Sözler şarkıya uymuyorsa kaydır. Bu şarkı için hatırlanır.")}>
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
        class="flex h-8 w-8 items-center justify-center rounded-xl text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
        title={t("Şarkı sözlerini panoya kopyala")}
        aria-label={t("Kopyala")}
      >
        <Icon name="copy" size={13} />
      </button>
      <button
        type="button"
        onclick={openCard}
        class="flex h-8 w-8 items-center justify-center rounded-xl text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
        title={t("Seçtiğin satırlardan paylaşılacak bir görsel hazırla")}
        aria-label={t("Söz Kartı")}
      >
        <Icon name="image" size={13} />
      </button>
    {/if}
    {#if wordless && !appState.calm}
      <button
        type="button"
        aria-pressed={appState.songWavesEnabled}
        onclick={() => appState.toggleSongWaves()}
        class="flex h-8 w-8 items-center justify-center rounded-xl transition-colors {appState.songWavesEnabled
          ? 'bg-white/[0.12] text-ink'
          : 'text-mid hover:bg-white/[0.08] hover:text-ink'}"
        title={t("Dalga animasyonunu aç/kapat")}
        aria-label={t("Dalga animasyonunu aç/kapat")}
      >
        <Icon name="waves" size={14} />
      </button>
    {/if}
    <button
      type="button"
      onclick={() => appState.toggleLyricsVisualizer()}
      class="flex h-8 w-8 items-center justify-center rounded-xl transition-colors {appState.lyricsVisualizerEnabled && !appState.calm
        ? 'bg-white/[0.12] text-ink'
        : 'text-mid hover:bg-white/[0.08] hover:text-ink'}"
      title={t("Albüm rengi temasını aç/kapat")}
      aria-label={t("Albüm Teması")}
    >
      <Icon name="disc" size={14} />
    </button>

    <div
      role="presentation"
      onpointerdown={(e) => carryPart(e, "lyrics")}
      title={t("Taşımak için sürükle")}
      class="flex h-8 w-7 cursor-grab items-center justify-center text-mid hover:text-ink active:cursor-grabbing"
    >
      <Icon name="grip" size={13} />
    </div>
    <PartMenu part="lyrics" />
    <button
      type="button"
      onclick={() => look.hide("lyrics")}
      class="flex h-8 w-8 items-center justify-center rounded-xl text-mid transition-colors hover:bg-white/[0.1] hover:text-white"
      title={t("Sözler görünümünden çık")}
      aria-label={t("Kapat")}
    >
      <Icon name="close" size={14} />
    </button>
  </div>

  <!-- Main Large Lyrics Stage -->
  <div
    role="region"
    aria-label={t("Şarkı sözleri")}
    bind:clientWidth={stageWidth}
    bind:clientHeight={stageHeight}
    class="no-scrollbar spox-lyrics-mask relative z-10 flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto {panel ? 'px-5 py-6' : 'px-8 py-10 sm:px-14'}"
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
      <!-- The name is in the player. The waves have the room. -->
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
      <!-- Half the height above and below, so that the first and the last line reach the middle too. -->
      <div class="@container mx-auto w-full {wide ? 'max-w-6xl' : 'max-w-4xl'}" style="padding-block: {stageHeight / 2}px;">
        {#each lyrics.synced as line, idx (line.timeMs + ":" + idx)}
          {@const isCurrent = idx === activeLineIndex}
          {@const opacity = lineOpacity(idx)}
          <button
            type="button"
            bind:this={lineEls[idx]}
            style:--line-opacity={opacity}
            style:font-size={fontSize}
            onclick={() => handleSeekLine(line.timeMs)}
            dir="auto"
            class="spox-big-lyric block w-full rounded-2xl px-3 py-2 {wide ? 'is-centered text-center' : 'text-start'} font-semibold leading-[1.3] tracking-tight text-white opacity-(--line-opacity) transition-[opacity,scale] duration-500 ease-out hover:opacity-80 focus-visible:opacity-80 {isCurrent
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
