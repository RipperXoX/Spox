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
    setPlaylistFollowed,
    setUserFollowed,
    type ProfilePerson,
  } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    userId?: string;
    /** The name the profile was opened with, for when Spotify cannot be reached. */
    name?: string;
  }

  let { userId, name }: Props = $props();
  const isOtherUser = $derived(Boolean(userId && userId !== spotifyStore.user?.id));

  let loading = $state(false);
  let profileError = $state<string | null>(null);
  let profileView = $state<UserProfileView | null>(null);
  let topArtists = $state<ArtistSummary[]>([]);
  let topTracks = $state<TrackItem[]>([]);
  let followedArtists = $state<ArtistSummary[]>([]);

  let followingFilter = $state<"all" | "users" | "artists">("all");
  let expandFollowing = $state(false);
  let expandFollowers = $state(false);
  let userFollowBusy = $state(false);
  let userFollowedOverride = $state<boolean | null>(null);
  let playlistSaveBusyId = $state<string | null>(null);

  const cleanTargetUserId = $derived.by(() => {
    if (!userId) return "";
    return userId.split(":").pop() ?? userId;
  });

  const isTargetUserFollowed = $derived.by(() => {
    if (userFollowedOverride !== null) return userFollowedOverride;
    if (!isOtherUser || !cleanTargetUserId) return false;
    const ownFollowing = memProfile?.following ?? [];
    return ownFollowing.some((p) => {
      const pid = p.uri.split(":").pop() ?? p.uri;
      return !p.isArtist && pid === cleanTargetUserId;
    });
  });

  $effect(() => {
    const _uid = userId;
    void _uid;
    userFollowedOverride = null;
  });

  async function toggleFollowUser() {
    if (!isOtherUser || !cleanTargetUserId || userFollowBusy) return;
    const next = !isTargetUserFollowed;
    userFollowBusy = true;
    userFollowedOverride = next;
    try {
      await setUserFollowed(cleanTargetUserId, next);
      // Keep own in-memory profile following list in sync.
      if (memProfile) {
        const targetUri = `spotify:user:${cleanTargetUserId}`;
        if (next) {
          if (!memProfile.following.some((p) => p.uri === targetUri)) {
            memProfile = {
              ...memProfile,
              followingCount: memProfile.followingCount + 1,
              following: [
                {
                  uri: targetUri,
                  name: displayName,
                  imageUrl: avatarSrc,
                  isArtist: false,
                },
                ...memProfile.following,
              ],
            };
          }
        } else {
          memProfile = {
            ...memProfile,
            followingCount: Math.max(0, memProfile.followingCount - 1),
            following: memProfile.following.filter((p) => (p.uri.split(":").pop() ?? p.uri) !== cleanTargetUserId),
          };
        }
      }
      spotifyStore.showToast(next ? `${displayName} takip ediliyor` : `${displayName} takipten çıkarıldı`);
    } catch (err) {
      userFollowedOverride = !next;
      spotifyStore.showToast(`Takip güncellenemedi: ${String(err)}`);
    } finally {
      userFollowBusy = false;
    }
  }

  function isPlaylistInLibrary(playlistId: string): boolean {
    return spotifyStore.playlists.some((p) => p.id === playlistId);
  }

  async function toggleSavePlaylist(pl: { id: string; name: string }) {
    if (playlistSaveBusyId === pl.id) return;
    const currentlySaved = isPlaylistInLibrary(pl.id);
    playlistSaveBusyId = pl.id;
    try {
      await setPlaylistFollowed(pl.id, !currentlySaved);
      if (currentlySaved) {
        spotifyStore.playlists = spotifyStore.playlists.filter((p) => p.id !== pl.id);
        spotifyStore.showToast(`"${pl.name}" kitaplıktan kaldırıldı`);
      } else {
        spotifyStore.showToast(`"${pl.name}" kitaplığına eklendi`);
        void spotifyStore.loadAuthenticatedData(true);
      }
    } catch (err) {
      spotifyStore.showToast(`Liste güncellenemedi: ${String(err)}`);
    } finally {
      playlistSaveBusyId = null;
    }
  }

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

  let playlistsSectionEl = $state<HTMLElement | null>(null);
  let followingSectionEl = $state<HTMLElement | null>(null);
  let followersSectionEl = $state<HTMLElement | null>(null);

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

  const followingUsersCount = $derived(displayFollowing.filter((p) => !p.isArtist).length);
  const followingArtistsCount = $derived(displayFollowing.filter((p) => p.isArtist).length);
  const filteredFollowing = $derived.by<ProfilePerson[]>(() => {
    if (followingFilter === "users") return displayFollowing.filter((p) => !p.isArtist);
    if (followingFilter === "artists") return displayFollowing.filter((p) => p.isArtist);
    return displayFollowing;
  });

  const displayFollowers = $derived<ProfilePerson[]>(profileView?.followers ?? []);
  const avatarSrc = $derived(
    isOtherUser ? (profileView?.imageUrl ?? null) : (profileView?.imageUrl || user?.avatarUrl || null)
  );
  const displayName = $derived(
    isOtherUser
      ? (profileView?.name ?? name ?? (profileError ? cleanTargetUserId : "Spotify Kullanıcısı"))
      : (profileView?.name ?? user?.displayName ?? "Spotify Kullanıcısı")
  );

  const displayPublicPlaylists = $derived.by(() => {
    if (profileView && profileView.publicPlaylists.length > 0) {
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

  // Deterministic subtle ambient hue per account name (pure CSS, zero network/GPU cost).
  function personHue(name: string): number {
    let hash = 0;
    for (let i = 0; i < name.length; i++) {
      hash = (hash * 31 + name.charCodeAt(i)) | 0;
    }
    return Math.abs(hash) % 360;
  }

  function openPerson(person: ProfilePerson) {
    if (person.isArtist) {
      tabsStore.openArtistTab({ uri: person.uri, name: person.name });
    } else {
      tabsStore.openUserProfileTab({ id: person.uri, name: person.name });
    }
  }

  function scrollToSection(el: HTMLElement | null) {
    if (!el) return;
    el.scrollIntoView({ behavior: appState.ecoMode ? "auto" : "smooth", block: "start" });
  }

  async function loadProfile(force = false) {
    if (!spotifyStore.isAuthenticated) return;
    if (isOtherUser && cleanTargetUserId) {
      loading = true;
      profileError = null;
      profileView = null;
      void getUserProfileView(force, cleanTargetUserId)
        .then((pv) => {
          if (pv) profileView = pv;
        })
        .catch((err) => {
          profileError = String(err || "Kullanıcı profili bulunamadı");
        })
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

{#snippet accountCard(person: ProfilePerson, roleLabel: string, compactGrid: boolean)}
  {@const hue = personHue(person.name)}
  <button
    type="button"
    onclick={() => openPerson(person)}
    class="group flex flex-col items-center rounded-2xl bg-[#16181d] px-3 py-3.5 text-center ring-1 ring-white/[0.06] transition-all duration-150 hover:-translate-y-0.5 hover:bg-[#1c1f26] hover:ring-white/[0.12] {compactGrid
      ? 'w-full'
      : 'w-36 shrink-0'}"
  >
    <div class="h-16 w-16 overflow-hidden rounded-full bg-[#111317] shadow-md ring-2 ring-white/[0.08] transition-transform duration-200 group-hover:scale-[1.05]">
      {#if person.imageUrl}
        <img
          src={cachedCoverUrl(person.imageUrl, 68)}
          alt={person.name}
          loading="lazy"
          decoding="async"
          class="h-full w-full object-cover"
        />
      {:else}
        <div
          class="flex h-full w-full items-center justify-center text-lg font-semibold text-[#eceef2]"
          style={`background: linear-gradient(135deg, hsla(${hue}, 55%, 45%, 0.45), hsla(${(hue + 32) % 360}, 50%, 35%, 0.25));`}
        >
          {person.name.slice(0, 1).toUpperCase()}
        </div>
      {/if}
    </div>

    <div class="mt-2.5 w-full truncate text-[12.5px] font-medium text-[#eceef2] group-hover:text-white">
      {person.name}
    </div>
    <span
      class="mt-1 rounded-full px-2 py-0.5 text-[10px] font-medium {person.isArtist
        ? 'bg-emerald-500/12 text-emerald-300'
        : 'bg-white/[0.06] text-[#989da8]'}"
    >
      {roleLabel}
    </span>
  </button>
{/snippet}

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <!-- Elevated Profile Hero Banner -->
  <div
    class="relative mb-7 overflow-hidden rounded-2xl bg-[#15171c] p-5 sm:p-6 ring-1 ring-white/[0.06]"
    style={appState.ecoMode
      ? ""
      : `background-image: radial-gradient(circle at 12% 10%, rgba(var(--spox-accent-rgb, 56, 217, 232), 0.14) 0%, rgba(21, 23, 28, 0) 58%);`}
  >
    <div class="relative flex flex-wrap items-center gap-5 sm:gap-6">
      <!-- Avatar -->
      <div class="relative shrink-0">
        {#if avatarSrc}
          <img
            src={cachedCoverUrl(avatarSrc, 112)}
            alt={displayName}
            class="h-24 w-24 sm:h-28 sm:w-28 rounded-full object-cover shadow-xl ring-2 ring-white/[0.1]"
          />
        {:else}
          {@const heroHue = personHue(displayName)}
          <div
            class="flex h-24 w-24 sm:h-28 sm:w-28 items-center justify-center rounded-full text-3xl font-semibold text-[#eceef2] shadow-xl ring-2 ring-white/[0.1]"
            style={`background: linear-gradient(135deg, hsla(${heroHue}, 60%, 48%, 0.45), hsla(${(heroHue + 40) % 360}, 55%, 36%, 0.2));`}
          >
            {displayName.slice(0, 1).toUpperCase()}
          </div>
        {/if}
      </div>

      <!-- Identity & Interactive Stats -->
      <div class="min-w-0 flex-1">
        <div class="flex flex-wrap items-center gap-2">
          <span class="text-[11px] font-semibold uppercase tracking-wider text-[#7d828e]">
            {isOtherUser ? "Kullanıcı Profili" : "Spotify Profili"}
          </span>
          {#if !isOtherUser && user?.product}
            <span class="rounded-full bg-[#38d9e8]/15 px-2.5 py-0.5 text-[10.5px] font-medium capitalize text-[#5eead4] ring-1 ring-[#38d9e8]/30">
              {user.product}
            </span>
          {/if}
        </div>

        <h1 class="mt-1 truncate text-2xl sm:text-3xl font-semibold tracking-tight text-[#eceef2]">
          {displayName}
        </h1>

        <div class="mt-3 flex flex-wrap items-center gap-2" class:hidden={isOtherUser && !profileView}>
          <button
            type="button"
            onclick={() => scrollToSection(playlistsSectionEl)}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.045] px-3 py-1.5 text-xs text-[#a5aab5] transition-colors hover:bg-white/[0.09] hover:text-white"
          >
            <strong class="font-semibold tabular-nums text-[#eceef2]">{displayPublicPlaylists.length}</strong>
            <span>Açık Liste</span>
          </button>

          <button
            type="button"
            onclick={() => scrollToSection(followersSectionEl)}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.045] px-3 py-1.5 text-xs text-[#a5aab5] transition-colors hover:bg-white/[0.09] hover:text-white"
          >
            <strong class="font-semibold tabular-nums text-[#eceef2]">
              {profileView?.followersCount ?? displayFollowers.length}
            </strong>
            <span>Takipçi</span>
          </button>

          <button
            type="button"
            onclick={() => scrollToSection(followingSectionEl)}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.045] px-3 py-1.5 text-xs text-[#a5aab5] transition-colors hover:bg-white/[0.09] hover:text-white"
          >
            <strong class="font-semibold tabular-nums text-[#eceef2]">
              {profileView?.followingCount ?? displayFollowing.length}
            </strong>
            <span>Takip Edilen</span>
          </button>
        </div>
      </div>

      <!-- Actions -->
      <div class="flex shrink-0 flex-wrap items-center gap-2 self-start sm:self-center">
        {#if isOtherUser}
          <button
            type="button"
            disabled={userFollowBusy}
            onclick={() => void toggleFollowUser()}
            class="inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-medium transition-colors disabled:opacity-50 {isTargetUserFollowed
              ? 'bg-white/[0.08] text-[#eceef2] ring-1 ring-white/[0.12] hover:bg-red-500/15 hover:text-red-300'
              : 'bg-[#38d9e8] text-[#0d1014] hover:opacity-90'}"
          >
            <Icon name={isTargetUserFollowed ? "check" : "plus"} size={13} />
            <span>{isTargetUserFollowed ? "Takip Ediliyor" : "Takip Et"}</span>
          </button>

          <button
            type="button"
            onclick={() => tabsStore.openTab({ id: "profile", title: "Profil", kind: "profile" })}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.1] hover:text-white"
          >
            <Icon name="user" size={13} />
            <span>Profilim</span>
          </button>
        {/if}

        {#if (isOtherUser && cleanTargetUserId) || user?.id}
          <button
            type="button"
            onclick={() => {
              const pid = (isOtherUser ? cleanTargetUserId : user?.id) ?? "";
              if (!pid) return;
              void navigator.clipboard
                .writeText(`https://open.spotify.com/user/${pid}`)
                .then(() => spotifyStore.showToast("Profil bağlantısı kopyalandı"));
            }}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.1] hover:text-white"
          >
            <Icon name="link" size={13} />
            <span>Paylaş</span>
          </button>
        {/if}

        <button
          type="button"
          disabled={loading}
          onclick={() => void loadProfile(true)}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.1] hover:text-white disabled:opacity-50"
        >
          <Icon name="refresh" size={13} />
          <span>{loading ? "Yükleniyor..." : "Yenile"}</span>
        </button>
      </div>
    </div>
  </div>

  {#if loading && isOtherUser && !profileView}
    <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
      {#each [1, 2, 3, 4] as s (s)}
        <div class="h-44 animate-pulse rounded-2xl bg-white/[0.03] ring-1 ring-white/[0.05]"></div>
      {/each}
    </div>
  {:else if isOtherUser && profileError && !profileView}
    <div class="rounded-2xl bg-white/[0.03] px-5 py-8 text-center ring-1 ring-white/[0.06]">
      <p class="text-xs font-medium text-[#d8dce3]">Kullanıcı profili bulunamadı</p>
      <p class="mt-1 text-[11px] text-[#7c818d]">
        “{cleanTargetUserId}” için Spotify profili açılamadı. Görünen ad yerine Spotify kullanıcı ID'sini veya profil linkini (<span class="text-[#989da8]">open.spotify.com/user/...</span>) kullanmayı dene.
      </p>
    </div>
  {:else}
    <!-- 1. Top Artists of the Month (Own profile) -->
    {#if !isOtherUser && topArtists.length > 0}
      <section class="mb-7">
        <div class="mb-3 flex items-center justify-between gap-2">
          <div>
            <h2 class="text-[14.5px] font-semibold tracking-tight text-[#eceef2]">
              Bu Ayın En Çok Dinlenen Sanatçıları
            </h2>
            <p class="text-[11px] text-[#787d89]">Son 4 haftada en çok dinlediklerin</p>
          </div>
          {@render scrollArrows(topArtistsRowEl)}
        </div>
        <div
          bind:this={topArtistsRowEl}
          onwheel={(e) => handleRowWheel(e, topArtistsRowEl)}
          class="no-scrollbar -mt-1 -ml-px flex gap-3.5 overflow-x-auto scroll-smooth pt-1 pl-px pb-1"
        >
          {#each topArtists as artist (artist.id)}
            <button
              type="button"
              onclick={() =>
                tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
              class="spox-cv-card group flex w-36 shrink-0 flex-col items-center rounded-2xl bg-[#16181d] p-3 text-center ring-1 ring-white/[0.05] transition-all hover:-translate-y-0.5 hover:bg-[#1c1f26]"
            >
              <div class="mb-2.5 aspect-square w-full overflow-hidden rounded-full bg-white/[0.05] ring-1 ring-white/[0.07]">
                {#if artist.imageUrl}
                  <img
                    src={cachedCoverUrl(artist.imageUrl, 160)}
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
              <div class="mt-0.5 text-[10.5px] text-[#7d828e]">Sanatçı</div>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    <!-- 2. Top Tracks of the Month (Own profile) -->
    {#if !isOtherUser && topTracks.length > 0}
      <section class="mb-7">
        <div class="mb-3">
          <h2 class="text-[14.5px] font-semibold tracking-tight text-[#eceef2]">
            Bu Ayın En Çok Dinlenen Parçaları
          </h2>
          <p class="text-[11px] text-[#787d89]">En sık tekrar ettiğin parçalar</p>
        </div>
        <div class="space-y-1 rounded-2xl bg-[#15171c] p-2 ring-1 ring-white/[0.06]">
          {#each topTracks as track, idx (track.id + ":" + idx)}
            {@const active = spotifyStore.playback?.track?.uri === track.uri}
            {@const liked = spotifyStore.isTrackLiked(track.id)}
            <div class="spox-cv-row group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 transition-colors hover:bg-white/[0.05]">
              <button
                type="button"
                onclick={() => void spotifyStore.playTrack(track)}
                class="flex min-w-0 flex-1 items-center gap-3 text-left"
              >
                <span class="w-5 text-right text-xs tabular-nums text-[#6d727e]">{idx + 1}</span>
                {#if !(appState.ecoMode && appState.ecoHideRowCovers)}
                  {#if track.albumImageUrl}
                    <img
                      src={cachedCoverUrl(track.albumImageUrl, 36)}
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
      <section bind:this={playlistsSectionEl} class="mb-7">
        <div class="mb-3 flex items-center justify-between gap-2">
          <div>
            <h2 class="text-[14.5px] font-semibold tracking-tight text-[#eceef2]">
              Herkese Açık Çalma Listeleri
            </h2>
            <p class="text-[11px] text-[#787d89]">{displayPublicPlaylists.length} çalma listesi</p>
          </div>
          {@render scrollArrows(publicPlaylistsRowEl)}
        </div>
        <div
          bind:this={publicPlaylistsRowEl}
          onwheel={(e) => handleRowWheel(e, publicPlaylistsRowEl)}
          class="no-scrollbar -mt-1 -ml-px flex gap-3.5 overflow-x-auto scroll-smooth pt-1 pl-px pb-1"
        >
          {#each displayPublicPlaylists as pl (pl.id)}
            <div
              role="button"
              tabindex="0"
              onclick={() => tabsStore.openPlaylistTab(pl)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  tabsStore.openPlaylistTab(pl);
                }
              }}
              class="spox-cv-card group flex w-44 shrink-0 cursor-pointer flex-col rounded-2xl bg-[#16181d] p-3 text-left ring-1 ring-white/[0.05] transition-all hover:-translate-y-0.5 hover:bg-[#1c1f26]"
            >
              <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
                <PlaylistCover
                  imageUrl={pl.imageUrl}
                  mosaicUrls={pl.mosaicUrls}
                  alt={pl.name}
                  sizeClass="h-full w-full"
                  roundedClass="rounded-xl"
                  iconSize={22}
                />
                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    void spotifyStore.playContext(pl.uri, false);
                  }}
                  class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#0d1014] opacity-0 shadow-lg transition-all duration-200 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105"
                  title="Listeyi çal"
                  aria-label="{pl.name} listesini çal"
                >
                  <Icon name="play" size={15} />
                </button>
              </div>
              <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{pl.name}</div>
              <div class="mt-0.5 flex items-center justify-between gap-1.5">
                <span class="truncate text-[11px] text-[#7d828e]">
                  {pl.trackCount > 0 ? `${pl.trackCount} parça` : (pl.description || pl.ownerName)}
                </span>
                {#if isOtherUser}
                  {@const saved = isPlaylistInLibrary(pl.id)}
                  <button
                    type="button"
                    disabled={playlistSaveBusyId === pl.id}
                    onclick={(e) => {
                      e.stopPropagation();
                      void toggleSavePlaylist(pl);
                    }}
                    class="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg transition-colors disabled:opacity-50 {saved
                      ? 'bg-[#38d9e8]/18 text-[#5eead4] hover:bg-red-500/15 hover:text-red-300'
                      : 'bg-white/[0.06] text-[#a5aab5] hover:bg-white/[0.14] hover:text-white'}"
                    title={saved ? "Kitaplıktan kaldır" : "Kitaplığa ekle"}
                    aria-label={saved ? "Kitaplıktan kaldır" : "Kitaplığa ekle"}
                  >
                    <Icon name={saved ? "check" : "plus"} size={12} />
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    <!-- 4. Takip Edilenler (Kullanıcı Hesapları & Sanatçılar) -->
    {#if displayFollowing.length > 0}
      <section bind:this={followingSectionEl} class="mb-7">
        <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-3">
            <div>
              <h2 class="text-[14.5px] font-semibold tracking-tight text-[#eceef2]">
                Takip Edilenler ({profileView?.followingCount ?? displayFollowing.length})
              </h2>
              <p class="text-[11px] text-[#787d89]">
                {followingUsersCount > 0
                  ? `${followingUsersCount} kullanıcı • ${followingArtistsCount} sanatçı`
                  : `${followingArtistsCount} sanatçı`}
              </p>
            </div>

            {#if followingUsersCount > 0 && followingArtistsCount > 0}
              <div class="flex gap-1 rounded-xl bg-[#111214] p-1 ring-1 ring-white/[0.05]">
                {#each [
                  { id: "all", label: `Tümü (${displayFollowing.length})` },
                  { id: "users", label: `Kullanıcılar (${followingUsersCount})` },
                  { id: "artists", label: `Sanatçılar (${followingArtistsCount})` },
                ] as tab (tab.id)}
                  {@const activeTab = followingFilter === tab.id}
                  <button
                    type="button"
                    onclick={() => (followingFilter = tab.id as "all" | "users" | "artists")}
                    class="rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors {activeTab
                      ? 'bg-[#38d9e8]/18 text-[#5eead4]'
                      : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
                  >
                    {tab.label}
                  </button>
                {/each}
              </div>
            {/if}
          </div>

          <div class="flex items-center gap-2">
            {#if filteredFollowing.length > 5}
              <button
                type="button"
                onclick={() => (expandFollowing = !expandFollowing)}
                class="rounded-lg bg-white/[0.05] px-2.5 py-1 text-[11px] text-[#a5aab5] transition-colors hover:bg-white/[0.1] hover:text-white"
              >
                {expandFollowing ? "Yatay Görünüm" : "Tümünü Gör"}
              </button>
            {/if}
            {#if !expandFollowing}
              {@render scrollArrows(followingRowEl)}
            {/if}
          </div>
        </div>

        {#if expandFollowing}
          <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
            {#each filteredFollowing as person (person.uri)}
              {@render accountCard(person, person.isArtist ? "Sanatçı" : "Kullanıcı", true)}
            {/each}
          </div>
        {:else}
          <div
            bind:this={followingRowEl}
            onwheel={(e) => handleRowWheel(e, followingRowEl)}
            class="no-scrollbar -mt-1 -ml-px flex gap-3 overflow-x-auto scroll-smooth pt-1 pl-px pb-1"
          >
            {#each filteredFollowing as person (person.uri)}
              {@render accountCard(person, person.isArtist ? "Sanatçı" : "Kullanıcı", false)}
            {/each}
          </div>
        {/if}
      </section>
    {/if}

    <!-- 5. Takipçiler (Kullanıcı Hesapları) -->
    {#if displayFollowers.length > 0}
      <section bind:this={followersSectionEl}>
        <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 class="text-[14.5px] font-semibold tracking-tight text-[#eceef2]">
              Takipçiler ({profileView?.followersCount ?? displayFollowers.length})
            </h2>
            <p class="text-[11px] text-[#787d89]">Profili takip eden kullanıcı hesapları</p>
          </div>

          <div class="flex items-center gap-2">
            {#if displayFollowers.length > 5}
              <button
                type="button"
                onclick={() => (expandFollowers = !expandFollowers)}
                class="rounded-lg bg-white/[0.05] px-2.5 py-1 text-[11px] text-[#a5aab5] transition-colors hover:bg-white/[0.1] hover:text-white"
              >
                {expandFollowers ? "Yatay Görünüm" : "Tümünü Gör"}
              </button>
            {/if}
            {#if !expandFollowers}
              {@render scrollArrows(followersRowEl)}
            {/if}
          </div>
        </div>

        {#if expandFollowers}
          <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
            {#each displayFollowers as person (person.uri)}
              {@render accountCard(person, "Takipçi", true)}
            {/each}
          </div>
        {:else}
          <div
            bind:this={followersRowEl}
            onwheel={(e) => handleRowWheel(e, followersRowEl)}
            class="no-scrollbar -mt-1 -ml-px flex gap-3 overflow-x-auto scroll-smooth pt-1 pl-px pb-1"
          >
            {#each displayFollowers as person (person.uri)}
              {@render accountCard(person, "Takipçi", false)}
            {/each}
          </div>
        {/if}
      </section>
    {/if}
  {/if}
</div>
