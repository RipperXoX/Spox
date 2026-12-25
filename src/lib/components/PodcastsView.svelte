<script module lang="ts">
  import type { PodcastEpisode, PodcastShow } from "../ipc/commands";

  let memShows: PodcastShow[] = [];
  let memShowsLoadedWithEngine = false;
  const memEpisodesByShow = new Map<string, PodcastEpisode[]>();
</script>

<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    cachedCoverUrl,
    getSavedShows,
    getShowEpisodes,
    playSpotify,
  } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  let shows = $state<PodcastShow[]>(memShows);
  let selectedShow = $state<PodcastShow | null>(null);
  let episodes = $state<PodcastEpisode[]>([]);
  let loadingShows = $state(false);
  let loadingEpisodes = $state(false);
  let errorText = $state<string | null>(null);
  let loadedWithEngine = $state(memShowsLoadedWithEngine);
  let episodesReqSeq = 0;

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
      const res = await getSavedShows(30, 0, force);
      shows = res;
      memShows = res;
      loadedWithEngine = withEngine;
      memShowsLoadedWithEngine = withEngine;
    } catch (err) {
      loadedWithEngine = withEngine;
      errorText = String(err);
    } finally {
      loadingShows = false;
    }
  }

  async function openShow(show: PodcastShow, force = false) {
    const seq = ++episodesReqSeq;
    selectedShow = show;
    const cached = !force ? memEpisodesByShow.get(show.id) : undefined;
    if (cached && cached.length > 0) {
      episodes = cached;
      loadingEpisodes = false;
      errorText = null;
      return;
    }
    loadingEpisodes = true;
    errorText = null;
    try {
      const res = await getShowEpisodes(show.id, 30, 0, force);
      memEpisodesByShow.set(show.id, res);
      if (seq === episodesReqSeq && selectedShow?.id === show.id) {
        episodes = res;
      }
    } catch (err) {
      if (seq === episodesReqSeq && selectedShow?.id === show.id) {
        errorText = String(err);
        episodes = [];
      }
    } finally {
      if (seq === episodesReqSeq && selectedShow?.id === show.id) {
        loadingEpisodes = false;
      }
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
      });
    } catch (err) {
      errorText = String(err);
    }
  }

  function formatMinutes(ms: number): string {
    const mins = Math.max(1, Math.round(ms / 60000));
    return `${mins} dk`;
  }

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
          ← Tüm Podcastler
        </button>
        <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">{selectedShow.name}</h1>
        <p class="mt-0.5 text-xs text-[#7d828e]">{selectedShow.publisher}</p>
      {:else}
        <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">Podcastler</h1>
        <p class="mt-0.5 text-xs text-[#7d828e]">Takip ettiğin programlar ve bölümler</p>
      {/if}
    </div>

    <button
      type="button"
      onclick={() => (selectedShow ? openShow(selectedShow, true) : loadShows(true))}
      class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white"
    >
      <Icon name="refresh" size={13} />
      <span>Yenile</span>
    </button>
  </div>

  {#if errorText}
    <div class="mb-4 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20">
      {errorText}
    </div>
  {/if}

  {#if selectedShow}
    {#if loadingEpisodes}
      <div class="flex flex-1 items-center justify-center text-xs text-[#757a86]">
        Bölümler yükleniyor...
      </div>
    {:else if episodes.length === 0}
      <div class="rounded-xl bg-white/[0.02] p-8 text-center text-xs text-[#727783]">
        Bölüm bulunamadı.
      </div>
    {:else}
      <div class="spox-page-scroll min-h-0 flex-1 space-y-2 overflow-y-auto">
        {#each episodes as ep (ep.id)}
          <button
            type="button"
            onclick={() => playEpisode(ep)}
            class="flex w-full items-start gap-3.5 rounded-xl bg-white/[0.03] p-3 text-left transition-colors hover:bg-white/[0.06]"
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
                {ep.releaseDate} • {formatMinutes(ep.durationMs)}
              </div>
            </div>
          </button>
        {/each}
      </div>
    {/if}
  {:else if loadingShows}
    <div class="flex flex-1 items-center justify-center text-xs text-[#757a86]">
      Podcastler yükleniyor...
    </div>
  {:else if shows.length === 0}
    <div class="rounded-xl bg-white/[0.02] p-10 text-center text-xs text-[#727783]">
      Takip ettiğin bir podcast görünmüyor.
    </div>
  {:else}
    <div class="spox-page-scroll min-h-0 flex-1 overflow-y-auto">
      <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {#each shows as show (show.id)}
          <button
            type="button"
            onclick={() => openShow(show)}
            class="flex items-center gap-3 rounded-xl bg-white/[0.03] p-3 text-left transition-colors hover:bg-white/[0.065]"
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
                {show.publisher} • {show.totalEpisodes} bölüm
              </div>
            </div>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>
