<script module lang="ts">
  import type {
    ArtistSummary,
    TrackItem,
    UserProfileView,
  } from "../ipc/commands";

  let memProfile: UserProfileView | null = null;
  let memTopArtists: ArtistSummary[] = [];
  let memTopTracks: TrackItem[] = [];
  let memFollowed: ArtistSummary[] = [];
  let memLoadedAt = 0;
  let memUserId: string | null = null;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import {
    cachedCoverUrl,
    getFollowedArtists,
    getTopArtistsMonth,
    getTopTracksMonth,
    getUserProfileView,
    type ProfilePerson,
  } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    userId?: string;
  }

  let { userId }: Props = $props();
  const isOtherUser = $derived(Boolean(userId && userId !== spotifyStore.user?.id));

  let loading = $state(false);
  let profileView = $state<UserProfileView | null>(null);
  let topArtists = $state<ArtistSummary[]>([]);
  let topTracks = $state<TrackItem[]>([]);
  let followedArtists = $state<ArtistSummary[]>([]);

  $effect(() => {
    if (!isOtherUser) {
      if (!profileView && memProfile) profileView = memProfile;
      if (topArtists.length === 0 && memTopArtists.length > 0) topArtists = memTopArtists;
      if (topTracks.length === 0 && memTopTracks.length > 0) topTracks = memTopTracks;
      if (followedArtists.length === 0 && memFollowed.length > 0) followedArtists = memFollowed;
    }
  });

  let topArtistsRowEl = $state<HTMLDivElement | null>(null);
  let publicPlaylistsRowEl = $state<HTMLDivElement | null>(null);
  let followingRowEl = $state<HTMLDivElement | null>(null);
  let followersRowEl = $state<HTMLDivElement | null>(null);

  const user = $derived(spotifyStore.user);

  const displayFollowing = $derived.by<ProfilePerson[]>(() => {
    if (profileView && profileView.following.length > 0) return profileView.following;
    return followedArtists.map((a) => ({
      uri: a.uri,
      name: a.name,
      imageUrl: a.imageUrl,
      isArtist: true,
    }));
  });

  const displayFollowers = $derived<ProfilePerson[]>(profileView?.followers ?? []);
  const avatarSrc = $derived(
    isOtherUser ? (profileView?.imageUrl ?? null) : (profileView?.imageUrl || user?.avatarUrl || null)
  );
  const displayName = $derived(
    isOtherUser
      ? (profileView?.name ?? "Spotify Kullanıcısı")
      : (profileView?.name ?? user?.displayName ?? "Spotify Kullanıcısı")
  );

  const displayPublicPlaylists = $derived.by(() => {
    if (profileView && profileView.publicPlaylists.length > 0) {
      // Prefer local library cover/mosaic metadata so mosaic playlists render crisply without 404s.
      return profileView.publicPlaylists.map((p) => {
        const local = spotifyStore.playlists.find((lp) => lp.id === p.id);
        return local
          ? {
              ...p,
              imageUrl: local.imageUrl ?? (local.mosaicUrls?.length ? null : p.imageUrl),
              trackCount: local.trackCount,
              mosaicUrls: local.mosaicUrls,
            }
          : p;
      });
    }
    if (isOtherUser) {
      return profileView?.publicPlaylists ?? [];
    }
    return spotifyStore.playlists;
  });

  async function loadProfile(force = false) {
    if (!spotifyStore.isAuthenticated) return;
    if (isOtherUser && userId) {
      loading = true;
      void getUserProfileView(force, userId)
        .then((pv) => {
          if (pv) profileView = pv;
        })
        .catch(() => {})
        .finally(() => {
          loading = false;
        });
      return;
    }
    const currentUid = spotifyStore.user?.id ?? null;
    if (memUserId && currentUid && memUserId !== currentUid) {
      memProfile = null;
      memTopArtists = [];
      memTopTracks = [];
      memFollowed = [];
      memLoadedAt = 0;
      profileView = null;
      topArtists = [];
      topTracks = [];
      followedArtists = [];
    }
    memUserId = currentUid;
    // Instant 0ms render from in-memory cache if fresh (< 3 min) and not manually refreshed.
    if (!force && memLoadedAt > 0 && Date.now() - memLoadedAt < 180_000 && memProfile) {
      return;
    }

    loading = true;
    let pending = 4;
    const doneOne = () => {
      pending -= 1;
      if (pending <= 0) {
        loading = false;
        memLoadedAt = Date.now();
      }
    };

    // Progressive parallel loading: each section appears the instant its data arrives!
    void getUserProfileView(force)
      .then((pv) => {
        if (pv) {
          profileView = pv;
          memProfile = pv;
        }
      })
      .catch(() => {})
      .finally(doneOne);

    void getTopArtistsMonth(14)
      .then((artists) => {
        topArtists = artists;
        memTopArtists = artists;
      })
      .catch(() => {})
      .finally(doneOne);

    void getTopTracksMonth(10)
      .then((tracks) => {
        topTracks = tracks;
        memTopTracks = tracks;
      })
      .catch(() => {})
      .finally(doneOne);

    void getFollowedArtists(24)
      .then((followed) => {
        followedArtists = followed;
        memFollowed = followed;
      })
      .catch(() => {})
      .finally(doneOne);
  }

  onMount(() => {
    void loadProfile(false);
  });

  function scrollRow(el: HTMLDivElement | null, dir: -1 | 1) {
    if (!el) return;
    const step = Math.max(320, Math.round(el.clientWidth * 0.72));
    el.scrollBy({ left: dir * step, behavior: "smooth" });
  }

  function handleRowWheel(e: WheelEvent, el: HTMLDivElement | null) {
    if (!el) return;
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    if (e.shiftKey && e.deltaY !== 0) {
      e.preventDefault();
      el.scrollLeft += e.deltaY;
    }
  }

  function formatDuration(ms: number): string {
    const total = Math.max(0, Math.floor(ms / 1000));
    const min = Math.floor(total / 60);
    const sec = total % 60;
    return `${min}:${sec.toString().padStart(2, "0")}`;
  }
</script>

{#snippet scrollArrows(el: HTMLDivElement | null)}
  <div class="flex items-center gap-1">
    <button
      type="button"
      onclick={() => scrollRow(el, -1)}
      class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
      aria-label="Sola kaydır"
    >
      <Icon name="chevron-left" size={14} />
    </button>
    <button
      type="button"
      onclick={() => scrollRow(el, 1)}
      class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
      aria-label="Sağa kaydır"
    >
      <Icon name="chevron-right" size={14} />
    </button>
  </div>
{/snippet}

<div class="no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto pb-6">
  <!-- Profile Hero Header -->
  <div class="mb-7 flex flex-wrap items-end gap-5 rounded-2xl bg-white/[0.03] p-5 ring-1 ring-white/[0.06]">
    {#if avatarSrc}
      <img
        src={cachedCoverUrl(avatarSrc)}
        alt={displayName}
        class="h-24 w-24 shrink-0 rounded-full object-cover shadow-lg ring-2 ring-white/[0.08]"
      />
    {:else}
      <div class="flex h-24 w-24 shrink-0 items-center justify-center rounded-full bg-gradient-to-br from-[#38d9e8]/30 to-[#5eead4]/10 text-3xl font-semibold text-[#5eead4] ring-2 ring-[#38d9e8]/30">
        {displayName.slice(0, 1).toUpperCase()}
      </div>
    {/if}

    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-2">
        <span class="text-[11px] font-medium uppercase tracking-wider text-[#7d828e]">
          Spotify Profili
        </span>
        {#if !isOtherUser && user?.product}
          <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10.5px] font-medium capitalize text-[#5eead4] ring-1 ring-[#38d9e8]/30">
            {user.product}
          </span>
        {/if}
      </div>
      <h1 class="mt-1 truncate text-2xl font-semibold tracking-tight text-[#eceef2]">
        {displayName}
      </h1>
      <div class="mt-2 flex flex-wrap items-center gap-3 text-xs text-[#989da8]">
        <span>
          <strong class="font-medium text-[#eceef2]">{displayPublicPlaylists.length}</strong> açık çalma listesi
        </span>
        <span class="opacity-40">•</span>
        <span>
          <strong class="font-medium text-[#eceef2]">{profileView?.followersCount ?? displayFollowers.length}</strong> takipçi
        </span>
        <span class="opacity-40">•</span>
        <span>
          <strong class="font-medium text-[#eceef2]">{profileView?.followingCount ?? displayFollowing.length}</strong> takip edilen
        </span>
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-2">
      {#if (isOtherUser && userId) || user?.id}
        <button
          type="button"
          onclick={() => {
            const pid = (isOtherUser ? userId : user?.id) ?? "";
            if (!pid) return;
            void navigator.clipboard
              .writeText(`https://open.spotify.com/user/${pid}`)
              .then(() => spotifyStore.showToast("Profil bağlantısı kopyalandı"));
          }}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white"
        >
          <Icon name="link" size={13} />
          <span>Paylaş</span>
        </button>
      {/if}
      <button
        type="button"
        disabled={loading}
        onclick={() => void loadProfile(true)}
        class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white disabled:opacity-50"
      >
        <Icon name="refresh" size={13} />
        <span>Yenile</span>
      </button>
    </div>
  </div>

  <!-- 1. Top Artists of the Month (Horizontal Carousel) -->
  {#if topArtists.length > 0}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Bu Ayın En Çok Dinlenen Sanatçıları
        </h2>
        {@render scrollArrows(topArtistsRowEl)}
      </div>
      <div
        bind:this={topArtistsRowEl}
        onwheel={(e) => handleRowWheel(e, topArtistsRowEl)}
        class="no-scrollbar flex gap-3.5 overflow-x-auto scroll-smooth pb-1"
      >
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

  <!-- 2. Top Tracks of the Month -->
  {#if topTracks.length > 0}
    <section class="mb-7">
      <h2 class="mb-3 text-[14px] font-semibold tracking-tight text-[#eceef2]">
        Bu Ayın En Çok Dinlenen Parçaları
      </h2>
      <div class="space-y-1 rounded-2xl bg-white/[0.025] p-2 ring-1 ring-white/[0.05]">
        {#each topTracks as track, idx (track.id + ":" + idx)}
          {@const active = spotifyStore.playback?.track?.uri === track.uri}
          {@const liked = spotifyStore.isTrackLiked(track.id)}
          <div class="group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 transition-colors hover:bg-white/[0.06]">
            <button
              type="button"
              onclick={() => void spotifyStore.playTrack(track)}
              class="flex min-w-0 flex-1 items-center gap-3 text-left"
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
            </button>
            <span class="hidden max-w-44 truncate text-xs text-[#787d89] md:inline">
              {track.albumName}
            </span>
            <div class="flex shrink-0 items-center gap-1">
              <AddToPlaylistMenu
                {track}
                position="up"
                triggerClass="opacity-0 group-hover:opacity-100"
              />
              <button
                type="button"
                onclick={() => void spotifyStore.toggleLikeTrack(track)}
                class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors {liked
                  ? 'text-[#38d9e8]'
                  : 'text-[#7c818d] opacity-0 group-hover:opacity-100 hover:text-white'}"
                title={liked ? "Beğenilenlerden çıkar" : "Beğen"}
                aria-label="Beğen"
              >
                <Icon name={liked ? "heart-filled" : "heart"} size={14} />
              </button>
            </div>
            <span class="w-10 text-right text-xs tabular-nums text-[#6d727e]">
              {formatDuration(track.durationMs)}
            </span>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <!-- 3. Herkese Açık Çalma Listeleri -->
  {#if displayPublicPlaylists.length > 0}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Herkese Açık Çalma Listeleri ({displayPublicPlaylists.length})
        </h2>
        {@render scrollArrows(publicPlaylistsRowEl)}
      </div>
      <div
        bind:this={publicPlaylistsRowEl}
        onwheel={(e) => handleRowWheel(e, publicPlaylistsRowEl)}
        class="no-scrollbar flex gap-3 overflow-x-auto scroll-smooth pb-1"
      >
        {#each displayPublicPlaylists as pl (pl.id)}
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
            <div class="truncate text-[11px] text-[#7d828e]">
              {pl.trackCount > 0 ? `${pl.trackCount} parça` : (pl.description || pl.ownerName)}
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- 4. Takip Edilenler (Following: Friends + Artists) -->
  {#if displayFollowing.length > 0}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Takip Edilenler ({profileView?.followingCount ?? displayFollowing.length})
        </h2>
        {@render scrollArrows(followingRowEl)}
      </div>
      <div
        bind:this={followingRowEl}
        onwheel={(e) => handleRowWheel(e, followingRowEl)}
        class="no-scrollbar flex gap-3 overflow-x-auto scroll-smooth pb-1"
      >
        {#each displayFollowing as person (person.uri)}
          <button
            type="button"
            onclick={() => {
              if (person.isArtist) {
                tabsStore.openArtistTab({ uri: person.uri, name: person.name });
              } else {
                tabsStore.openUserProfileTab({ id: person.uri, name: person.name });
              }
            }}
            class="flex w-32 shrink-0 cursor-pointer flex-col items-center rounded-2xl bg-white/[0.03] p-2.5 text-center transition-colors hover:bg-white/[0.07]"
          >
            <div class="mb-2 aspect-square w-full overflow-hidden rounded-full bg-white/[0.05]">
              {#if person.imageUrl}
                <img
                  src={cachedCoverUrl(person.imageUrl)}
                  alt={person.name}
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-cover"
                />
              {:else}
                <div class="flex h-full w-full items-center justify-center text-base font-semibold text-[#5eead4]">
                  {person.name.slice(0, 1).toUpperCase()}
                </div>
              {/if}
            </div>
            <div class="w-full truncate text-xs font-medium text-[#eceef2]">{person.name}</div>
            <div class="text-[10.5px] text-[#7d828e]">
              {person.isArtist ? "Sanatçı" : "Profil"}
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- 5. Takipçiler (Followers) -->
  {#if displayFollowers.length > 0}
    <section>
      <div class="mb-3 flex items-center justify-between gap-2">
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Takipçiler ({profileView?.followersCount ?? displayFollowers.length})
        </h2>
        {@render scrollArrows(followersRowEl)}
      </div>
      <div
        bind:this={followersRowEl}
        onwheel={(e) => handleRowWheel(e, followersRowEl)}
        class="no-scrollbar flex gap-3 overflow-x-auto scroll-smooth pb-1"
      >
        {#each displayFollowers as person (person.uri)}
          <button
            type="button"
            onclick={() => tabsStore.openUserProfileTab({ id: person.uri, name: person.name })}
            class="flex w-32 shrink-0 cursor-pointer flex-col items-center rounded-2xl bg-white/[0.03] p-2.5 text-center transition-colors hover:bg-white/[0.07]"
          >
            <div class="mb-2 aspect-square w-full overflow-hidden rounded-full bg-white/[0.05]">
              {#if person.imageUrl}
                <img
                  src={cachedCoverUrl(person.imageUrl)}
                  alt={person.name}
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-cover"
                />
              {:else}
                <div class="flex h-full w-full items-center justify-center text-base font-semibold text-[#5eead4]">
                  {person.name.slice(0, 1).toUpperCase()}
                </div>
              {/if}
            </div>
            <div class="w-full truncate text-xs font-medium text-[#eceef2]">{person.name}</div>
            <div class="text-[10.5px] text-[#7d828e]">Takipçi</div>
          </button>
        {/each}
      </div>
    </section>
  {/if}
</div>
