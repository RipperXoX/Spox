<script module lang="ts">
  import type { PodcastEpisode, PodcastShow } from "../ipc/commands";

  let memShows: PodcastShow[] = [];
  let memShowsLoadedWithEngine = false;
  let memSession = -1;
  const memEpisodesByShow = new Map<string, { episodes: PodcastEpisode[]; hasMore: boolean }>();
  const SHOW_PAGE = 50;
  const EPISODE_PAGE = 30;
</script>

<script lang="ts">
  import { t } from "../i18n";
  import { onMount, untrack } from "svelte";
  import {
    cachedCoverUrl,
    getSavedShows,
    getShowEpisodes,
    setShowFollowed,
  } from "../ipc/commands";
  import { episodeProgress } from "../episodeProgress";
  import { errorMessage } from "../errorMessage";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  // Another account may have signed in since this page was last open.
  if (memSession !== spotifyStore.sessionEpoch) {
    memSession = spotifyStore.sessionEpoch;
    memShows = [];
    memShowsLoadedWithEngine = false;
  }

  let shows = $state<PodcastShow[]>(memShows);
  let selectedShow = $state<PodcastShow | null>(null);
  let episodes = $state<PodcastEpisode[]>([]);
  let loadingShows = $state(false);
  let loadingEpisodes = $state(false);
  let hasMoreEpisodes = $state(false);
  let loadingMore = $state(false);
  let changingFollow = $state(false);
  let errorText = $state<string | null>(null);
  let loadedWithEngine = $state(memShowsLoadedWithEngine);
  let episodesReqSeq = 0;

  const following = $derived(shows.some((s) => s.id === selectedShow?.id));
  // Read again whenever another song or episode plays, or it stops.
  const progress = $derived.by(() => {
    void spotifyStore.playback?.track?.uri;
    void spotifyStore.playback?.isPlaying;
    return episodeProgress();
  });

  const engineRunning = $derived(Boolean(spotifyStore.localEngine?.running));

  $effect(() => {
    const ready = engineRunning;
    const busy = loadingShows;
    if (!ready || busy) return;
    untrack(() => {
      if (!loadedWithEngine) {
        void loadShows(shows.length === 0);
      }
    });
  });

  async function loadShows(force = false) {
    if (loadingShows) return;
    loadingShows = true;
    errorText = null;
    const withEngine = Boolean(spotifyStore.localEngine?.running);
    try {
      const all: PodcastShow[] = [];
      for (let offset = 0; offset < 500; offset += SHOW_PAGE) {
        const page = await getSavedShows(SHOW_PAGE, offset, force);
        all.push(...page.filter((s) => !all.some((known) => known.id === s.id)));
        if (page.length < SHOW_PAGE) break;
      }
      shows = all;
      memShows = all;
      loadedWithEngine = withEngine;
      memShowsLoadedWithEngine = withEngine;
    } catch (err) {
      loadedWithEngine = withEngine;
      errorText = errorMessage(err);
    } finally {
      loadingShows = false;
    }
  }

  async function openShow(show: PodcastShow, force = false) {
    const seq = ++episodesReqSeq;
    selectedShow = show;
    const cached = !force ? memEpisodesByShow.get(show.id) : undefined;
    if (cached && cached.episodes.length > 0) {
      episodes = cached.episodes;
      hasMoreEpisodes = cached.hasMore;
      loadingEpisodes = false;
      errorText = null;
      return;
    }
    loadingEpisodes = true;
    errorText = null;
    try {
      const res = await getShowEpisodes(show.id, EPISODE_PAGE, 0, force);
      const hasMore = res.length === EPISODE_PAGE;
      memEpisodesByShow.set(show.id, { episodes: res, hasMore });
      if (seq === episodesReqSeq && selectedShow?.id === show.id) {
        episodes = res;
        hasMoreEpisodes = hasMore;
      }
    } catch (err) {
      if (seq === episodesReqSeq && selectedShow?.id === show.id) {
        errorText = errorMessage(err);
        episodes = [];
      }
    } finally {
      if (seq === episodesReqSeq && selectedShow?.id === show.id) {
        loadingEpisodes = false;
      }
    }
  }

  async function loadMoreEpisodes() {
    const show = selectedShow;
    if (!show || loadingMore) return;
    const seq = episodesReqSeq;
    loadingMore = true;
    try {
      const page = await getShowEpisodes(show.id, EPISODE_PAGE, episodes.length);
      if (seq !== episodesReqSeq) return;
      episodes = [...episodes, ...page.filter((e) => !episodes.some((known) => known.id === e.id))];
      hasMoreEpisodes = page.length === EPISODE_PAGE;
      memEpisodesByShow.set(show.id, { episodes, hasMore: hasMoreEpisodes });
    } catch (err) {
      errorText = errorMessage(err);
    } finally {
      loadingMore = false;
    }
  }

  async function toggleFollow() {
    const show = selectedShow;
    if (!show || changingFollow) return;
    const follow = !following;
    changingFollow = true;
    try {
      await setShowFollowed(show.id, follow);
      shows = follow ? [show, ...shows] : shows.filter((s) => s.id !== show.id);
      memShows = shows;
      spotifyStore.showToast(follow ? t("\"{0}\" takip ediliyor", show.name) : t("\"{0}\" takipten çıkarıldı", show.name));
    } catch (err) {
      spotifyStore.showToast(t("Takip değiştirilemedi: {0}", errorMessage(err)));
    } finally {
      changingFollow = false;
    }
  }

  async function playEpisode(ep: PodcastEpisode) {
    try {
      await spotifyStore.playTrack({
        id: ep.id,
        uri: ep.uri,
        name: ep.name,
        artists: [selectedShow?.publisher || selectedShow?.name || "Podcast"],
        artistUris: [],
        albumName: selectedShow?.name ?? "Podcast",
        albumUri: selectedShow?.uri ?? null,
        albumImageUrl: ep.imageUrl ?? selectedShow?.imageUrl ?? null,
        durationMs: ep.durationMs,
        explicit: false,
      }, undefined, episodeProgress()[ep.id]?.positionMs ?? 0);
    } catch (err) {
      errorText = errorMessage(err);
    }
  }

  function formatMinutes(ms: number): string {
    const mins = Math.max(1, Math.round(ms / 60000));
    return t("{0} dk", mins);
  }

  // Asked for by a pasted link.
  $effect(() => {
    const show = appState.showToOpen;
    if (!show) return;
    untrack(() => {
      appState.showToOpen = null;
      void openShow(show);
    });
  });

  onMount(() => {
    void loadShows(false);
  });
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="mb-5 flex shrink-0 items-center justify-between">
    <div>
      {#if selectedShow}
        <button
          type="button"
          onclick={() => (selectedShow = null)}
          class="mb-1 text-xs text-[#878c98] hover:text-[#eceef2]"
        >
          {t("← Tüm Podcastler")}
        </button>
        <h1 class="text-2xl font-bold tracking-tight text-[#eceef2]">{selectedShow.name}</h1>
        <p class="mt-0.5 text-xs text-[#7d828e]">{selectedShow.publisher}</p>
      {:else}
        <h1 class="text-2xl font-bold tracking-tight text-[#eceef2]">{t("Podcastler")}</h1>
        <p class="mt-0.5 text-xs text-[#7d828e]">{t("Takip ettiğin programlar ve bölümler")}</p>
      {/if}
    </div>

    <div class="flex shrink-0 items-center gap-2">
    {#if selectedShow}
      <button
        type="button"
        disabled={changingFollow}
        onclick={() => void toggleFollow()}
        aria-pressed={following}
        class="inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs transition-colors disabled:opacity-50 {following
          ? 'bg-white/[0.05] text-[#b7bcc6] hover:bg-white/[0.09]'
          : 'bg-white/[0.1] text-[#eceef2] hover:bg-white/[0.08]'}"
      >
        <Icon name={following ? "check" : "plus"} size={13} />
        <span>{following ? t("Takip Ediliyor") : t("Takip Et")}</span>
      </button>
    {/if}
    <button
      type="button"
      onclick={() => (selectedShow ? openShow(selectedShow, true) : loadShows(true))}
      class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white"
    >
      <Icon name="refresh" size={13} />
      <span>{t("Yenile")}</span>
    </button>
    </div>
  </div>

  {#if errorText}
    <div class="mb-4 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20">
      {errorText}
    </div>
  {/if}

  {#if selectedShow}
    {#if loadingEpisodes}
      <div class="flex flex-1 items-center justify-center text-xs text-[#757a86]">
        {t("Bölümler yükleniyor...")}
      </div>
    {:else if episodes.length === 0}
      <div class="p-8 text-center text-xs text-[#727783]">
        {errorText ? t("Bölümler yüklenemedi. Yenile ile tekrar dene.") : t("Bölüm bulunamadı.")}
      </div>
    {:else}
      <div class="spox-page-scroll min-h-0 flex-1 overflow-y-auto">
        <div class="-mx-3 space-y-0.5">
        {#each episodes as ep (ep.id)}
          {@const left = progress[ep.id]}
          <button
            type="button"
            onclick={() => playEpisode(ep)}
            class="flex w-full items-start gap-3.5 rounded-xl p-3 text-left transition-colors hover:bg-white/[0.06]"
          >
            {#if ep.imageUrl}
              <img
                src={cachedCoverUrl(ep.imageUrl, 48)}
                alt={ep.name}
                loading="lazy"
                decoding="async"
                class="h-12 w-12 shrink-0 rounded-lg object-cover"
              />
            {:else}
              <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                <Icon name="podcast" size={18} />
              </div>
            {/if}

            <div class="min-w-0 flex-1">
              <div class="truncate text-[13px] font-medium text-[#eceef2]">{ep.name}</div>
              <p class="mt-0.5 line-clamp-2 text-[11.5px] leading-relaxed text-[#878c98]">
                {ep.description}
              </p>
              <div class="mt-1.5 text-[11px] text-[#6d727e]">
                {ep.releaseDate} •
                {#if left?.done}
                  {t("{0} • Dinlendi", formatMinutes(ep.durationMs))}
                {:else if left}
                  {t("{0} kaldı", formatMinutes(ep.durationMs - left.positionMs))}
                {:else}
                  {formatMinutes(ep.durationMs)}
                {/if}
              </div>
              {#if left && !left.done}
                <div class="mt-1.5 h-1 max-w-56 overflow-hidden rounded-full bg-white/[0.08]">
                  <div
                    class="h-full rounded-full bg-[#38d9e8]"
                    style="width: {Math.min(100, (left.positionMs / ep.durationMs) * 100)}%"
                  ></div>
                </div>
              {/if}
            </div>
          </button>
        {/each}
        </div>
        {#if hasMoreEpisodes}
          <div class="flex justify-center py-3">
            <button
              type="button"
              disabled={loadingMore}
              onclick={() => void loadMoreEpisodes()}
              class="rounded-xl bg-white/[0.05] px-4 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] disabled:opacity-50"
            >
              {loadingMore ? t("Yükleniyor...") : t("Daha Eski Bölümler")}
            </button>
          </div>
        {/if}
      </div>
    {/if}
  {:else if loadingShows}
    <div class="flex flex-1 items-center justify-center text-xs text-[#757a86]">
      {t("Podcastler yükleniyor...")}
    </div>
  {:else if shows.length === 0}
    <div class="p-10 text-center text-xs text-[#727783]">
      {errorText
        ? t("Podcastlerin yüklenemedi. Yenile ile tekrar dene.")
        : t("Takip ettiğin bir podcast görünmüyor.")}
    </div>
  {:else}
    <div class="spox-page-scroll min-h-0 flex-1 overflow-y-auto">
      <div class="-mx-3 grid gap-1 sm:grid-cols-2 lg:grid-cols-3">
        {#each shows as show (show.id)}
          <button
            type="button"
            onclick={() => openShow(show)}
            class="flex items-center gap-3 rounded-xl p-3 text-left transition-colors hover:bg-white/[0.06]"
          >
            {#if show.imageUrl}
              <img
                src={cachedCoverUrl(show.imageUrl, 48)}
                alt={show.name}
                loading="lazy"
                decoding="async"
                class="h-12 w-12 shrink-0 rounded-lg object-cover"
              />
            {:else}
              <div class="flex h-12 w-12 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                <Icon name="podcast" size={18} />
              </div>
            {/if}
            <div class="min-w-0">
              <div class="truncate text-[13px] font-medium text-[#eceef2]">{show.name}</div>
              <div class="truncate text-[11.5px] text-[#7d828e]">
                {t("{0} • {1} bölüm", show.publisher, show.totalEpisodes)}
              </div>
            </div>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>
