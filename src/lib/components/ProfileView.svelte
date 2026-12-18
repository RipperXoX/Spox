<script lang="ts">
  import { onMount } from "svelte";
  import {
    cachedCoverUrl,
    getFollowedArtists,
    getTopArtistsMonth,
    getTopTracksMonth,
    type ArtistSummary,
    type TrackItem,
  } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  let loading = $state(false);
  let topArtists = $state<ArtistSummary[]>([]);
  let topTracks = $state<TrackItem[]>([]);
  let followedArtists = $state<ArtistSummary[]>([]);

  const user = $derived(spotifyStore.user);

  async function loadProfile() {
    if (!spotifyStore.isAuthenticated) return;
    loading = true;
    try {
      const [artists, tracks, followed] = await Promise.all([
        getTopArtistsMonth(12).catch(() => []),
        getTopTracksMonth(10).catch(() => []),
        getFollowedArtists(20).catch(() => []),
      ]);
      topArtists = artists;
      topTracks = tracks;
      followedArtists = followed;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void loadProfile();
  });

  function formatDuration(ms: number): string {
    const total = Math.max(0, Math.floor(ms / 1000));
    const min = Math.floor(total / 60);
    const sec = total % 60;
    return `${min}:${sec.toString().padStart(2, "0")}`;
  }
</script>

<div class="no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto pb-6">
  <!-- Profile Hero Header -->
  <div class="mb-7 flex flex-wrap items-end gap-5 rounded-2xl bg-white/[0.03] p-5 ring-1 ring-white/[0.06]">
    {#if user?.avatarUrl}
      <img
        src={cachedCoverUrl(user.avatarUrl)}
        alt={user.displayName}
        class="h-24 w-24 shrink-0 rounded-full object-cover shadow-lg ring-2 ring-white/[0.08]"
      />
    {:else}
      <div class="flex h-24 w-24 shrink-0 items-center justify-center rounded-full bg-gradient-to-br from-[#38d9e8]/30 to-[#5eead4]/10 text-3xl font-semibold text-[#5eead4] ring-2 ring-[#38d9e8]/30">
        {(user?.displayName ?? "S").slice(0, 1).toUpperCase()}
      </div>
    {/if}

    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-2">
        <span class="text-[11px] font-medium uppercase tracking-wider text-[#7d828e]">
          Spotify Profili
        </span>
        {#if user?.product}
          <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10.5px] font-medium capitalize text-[#5eead4] ring-1 ring-[#38d9e8]/30">
            {user.product}
          </span>
        {/if}
      </div>
      <h1 class="mt-1 truncate text-2xl font-semibold tracking-tight text-[#eceef2]">
        {user?.displayName ?? "Spotify Kullanıcısı"}
      </h1>
      <div class="mt-2 flex flex-wrap items-center gap-3 text-xs text-[#989da8]">
        <span><strong class="font-medium text-[#eceef2]">{spotifyStore.playlists.length}</strong> çalma listesi</span>
        <span class="opacity-40">•</span>
        <span>
          <strong class="font-medium text-[#eceef2]">{spotifyStore.likedTotal || Object.keys(spotifyStore.likedIds).length}</strong> beğenilen parça
        </span>
        {#if followedArtists.length > 0}
          <span class="opacity-40">•</span>
          <span><strong class="font-medium text-[#eceef2]">{followedArtists.length}</strong> takip edilen sanatçı</span>
        {/if}
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-2">
      <button
        type="button"
        onclick={() => {
          appState.rightPaneMode = "friends";
          tabsStore.openNowPlayingSplit();
        }}
        class="inline-flex items-center gap-1.5 rounded-xl bg-[#38d9e8]/15 px-3.5 py-2 text-xs font-medium text-[#5eead4] ring-1 ring-[#38d9e8]/35 transition-colors hover:bg-[#38d9e8]/25"
      >
        <Icon name="users" size={14} />
        <span>Arkadaş Etkinliği</span>
      </button>
      <button
        type="button"
        disabled={loading}
        onclick={() => void loadProfile()}
        class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white disabled:opacity-50"
      >
        <Icon name="refresh" size={13} />
        <span>Yenile</span>
      </button>
    </div>
  </div>

  <!-- Top Artists of the Month -->
  {#if topArtists.length > 0}
    <section class="mb-7">
      <h2 class="mb-3 text-[14px] font-semibold tracking-tight text-[#eceef2]">
        Bu Ayın En Çok Dinlenen Sanatçıları
      </h2>
      <div class="no-scrollbar flex gap-3.5 overflow-x-auto pb-1">
        {#each topArtists as artist (artist.id)}
          <button
            type="button"
            onclick={() =>
              tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
            class="group flex w-36 shrink-0 flex-col items-center rounded-2xl bg-white/[0.03] p-3 text-center transition-colors hover:bg-white/[0.07]"
          >
            <div class="mb-2 aspect-square w-full overflow-hidden rounded-full bg-white/[0.05]">
              {#if artist.imageUrl}
                <img
                  src={cachedCoverUrl(artist.imageUrl)}
                  alt={artist.name}
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.04]"
                />
              {:else}
                <div class="flex h-full w-full items-center justify-center text-[#6d727e]">
                  <Icon name="music" size={24} />
                </div>
              {/if}
            </div>
            <div class="w-full truncate text-[12.5px] font-medium text-[#eceef2]">{artist.name}</div>
            <div class="text-[11px] text-[#7d828e]">Sanatçı</div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Top Tracks of the Month -->
  {#if topTracks.length > 0}
    <section class="mb-7">
      <h2 class="mb-3 text-[14px] font-semibold tracking-tight text-[#eceef2]">
        Bu Ayın En Çok Dinlenen Parçaları
      </h2>
      <div class="space-y-1 rounded-2xl bg-white/[0.025] p-2 ring-1 ring-white/[0.05]">
        {#each topTracks as track, idx (track.id + ":" + idx)}
          {@const active = spotifyStore.playback?.track?.uri === track.uri}
          <button
            type="button"
            onclick={() => void spotifyStore.playTrack(track)}
            class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.06]"
          >
            <span class="w-5 text-right text-xs tabular-nums text-[#6d727e]">{idx + 1}</span>
            {#if track.albumImageUrl}
              <img
                src={cachedCoverUrl(track.albumImageUrl)}
                alt={track.albumName}
                loading="lazy"
                decoding="async"
                class="h-9 w-9 shrink-0 rounded-lg object-cover"
              />
            {:else}
              <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                <Icon name="music" size={14} />
              </div>
            {/if}
            <div class="min-w-0 flex-1">
              <div class="truncate text-[13px] font-medium {active ? 'text-[#38d9e8]' : 'text-[#eceef2]'}">
                {track.name}
              </div>
              <div class="truncate text-[11.5px] text-[#7d828e]">{track.artists.join(", ")}</div>
            </div>
            <span class="hidden max-w-44 truncate text-xs text-[#787d89] md:inline">
              {track.albumName}
            </span>
            <span class="w-10 text-right text-xs tabular-nums text-[#6d727e]">
              {formatDuration(track.durationMs)}
            </span>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Followed Artists -->
  {#if followedArtists.length > 0}
    <section class="mb-7">
      <h2 class="mb-3 text-[14px] font-semibold tracking-tight text-[#eceef2]">
        Takip Edilen Sanatçılar ({followedArtists.length})
      </h2>
      <div class="no-scrollbar flex gap-3 overflow-x-auto pb-1">
        {#each followedArtists as artist (artist.id)}
          <button
            type="button"
            onclick={() =>
              tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
            class="flex w-32 shrink-0 flex-col items-center rounded-2xl bg-white/[0.03] p-2.5 text-center transition-colors hover:bg-white/[0.07]"
          >
            <div class="mb-2 aspect-square w-full overflow-hidden rounded-full bg-white/[0.05]">
              {#if artist.imageUrl}
                <img
                  src={cachedCoverUrl(artist.imageUrl)}
                  alt={artist.name}
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-cover"
                />
              {:else}
                <div class="flex h-full w-full items-center justify-center text-[#6d727e]">
                  <Icon name="music" size={20} />
                </div>
              {/if}
            </div>
            <div class="w-full truncate text-xs font-medium text-[#eceef2]">{artist.name}</div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- User Playlists -->
  {#if spotifyStore.playlists.length > 0}
    <section>
      <h2 class="mb-3 text-[14px] font-semibold tracking-tight text-[#eceef2]">
        Çalma Listelerin ({spotifyStore.playlists.length})
      </h2>
      <div class="no-scrollbar flex gap-3 overflow-x-auto pb-1">
        {#each spotifyStore.playlists as pl (pl.id)}
          <button
            type="button"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            class="flex w-40 shrink-0 flex-col rounded-2xl bg-white/[0.03] p-3 text-left transition-colors hover:bg-white/[0.07]"
          >
            <div class="mb-2 aspect-square w-full overflow-hidden rounded-xl">
              <PlaylistCover
                imageUrl={pl.imageUrl}
                mosaicUrls={pl.mosaicUrls}
                alt={pl.name}
                sizeClass="h-full w-full"
                roundedClass="rounded-xl"
                iconSize={22}
              />
            </div>
            <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{pl.name}</div>
            <div class="text-[11px] text-[#7d828e]">{pl.trackCount} parça</div>
          </button>
        {/each}
      </div>
    </section>
  {/if}
</div>
