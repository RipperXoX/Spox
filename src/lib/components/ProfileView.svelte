<script module lang="ts">
  import type {
    ArtistSummary,
    PlaylistSummary,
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
  import { errorMessage } from "../errorMessage";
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

  type ProfileTab = "overview" | "playlists" | "following" | "followers";
  let activeSection = $state<ProfileTab>("overview");
  let listFilter = $state("");
  let followingFilter = $state<"all" | "users" | "artists">("all");
  /// The people the signed-in account follows, for the follow button on other profiles.
  let ownFollowing = $state<ProfilePerson[]>(memProfile?.following ?? []);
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
        ownFollowing = memProfile.following;
      }
      spotifyStore.showToast(next ? `${displayName} takip ediliyor` : `${displayName} takipten çıkarıldı`);
    } catch (err) {
      userFollowedOverride = !next;
      spotifyStore.showToast(`Takip güncellenemedi: ${errorMessage(err)}`);
    } finally {
      userFollowBusy = false;
    }
  }

  function isPlaylistInLibrary(playlistId: string): boolean {
    return spotifyStore.playlists.some((p) => p.id === playlistId);
  }

  async function toggleSavePlaylist(pl: PlaylistSummary) {
    if (playlistSaveBusyId === pl.id) return;
    const currentlySaved = isPlaylistInLibrary(pl.id);
    playlistSaveBusyId = pl.id;
    try {
      await setPlaylistFollowed(pl.id, !currentlySaved);
      if (currentlySaved) {
        spotifyStore.playlists = spotifyStore.playlists.filter((p) => p.id !== pl.id);
        spotifyStore.showToast(`"${pl.name}" kitaplıktan kaldırıldı`);
      } else {
        spotifyStore.addPlaylistToList(pl);
        spotifyStore.showToast(`"${pl.name}" kitaplığına eklendi`);
      }
    } catch (err) {
      spotifyStore.showToast(`Liste güncellenemedi: ${errorMessage(err)}`);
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

  const PREVIEW_COUNT = 6;
  const cardGrid = "grid grid-cols-[repeat(auto-fill,minmax(136px,1fr))] gap-x-5 gap-y-6";

  // Deterministic subtle ambient hue per account name (pure CSS, zero network/GPU cost).
  function personHue(name: string): number {
    let hash = 0;
    for (let i = 0; i < name.length; i++) {
      hash = (hash * 31 + name.charCodeAt(i)) | 0;
    }
    return Math.abs(hash) % 360;
  }

  const heroHue = $derived(personHue(displayName));

  const WALL_COVERS = 12;
  const WALL_ROWS = [0, 5, 9, 2];
  /// Covers of what this person listens to, for the wall behind the name.
  const wallCovers = $derived.by<string[]>(() => {
    if (appState.ecoMode) return [];
    const own = isOtherUser
      ? []
      : [...topTracks, ...spotifyStore.recentTracks.map((entry) => entry.track)].map((t) => t.albumImageUrl);
    const covers = new Set([
      ...own,
      ...displayPublicPlaylists.flatMap((p) => [p.imageUrl, ...(p.mosaicUrls ?? [])]),
      ...displayFollowing.filter((p) => p.isArtist).map((p) => p.imageUrl),
    ]);
    const found = [...covers].filter((url) => url != null);
    // A handful repeated all over would look like a mistake.
    return found.length < 5 ? [] : found.slice(0, WALL_COVERS);
  });

  function openPerson(person: ProfilePerson) {
    if (person.isArtist) {
      tabsStore.openArtistTab({ uri: person.uri, name: person.name });
    } else {
      tabsStore.openUserProfileTab({ id: person.uri, name: person.name });
    }
  }

  function openSection(section: ProfileTab) {
    activeSection = section;
    listFilter = "";
  }

  function findPeople() {
    appState.searchPeopleFirst = true;
    tabsStore.openTab({ id: "search", title: "Keşfet & Ara", kind: "search" });
  }

  const matches = (text: string) =>
    text.toLocaleLowerCase("tr").includes(listFilter.trim().toLocaleLowerCase("tr"));
  const shownPlaylists = $derived(displayPublicPlaylists.filter((p) => matches(p.name)));
  const shownFollowing = $derived(filteredFollowing.filter((p) => matches(p.name)));
  const shownFollowers = $derived(displayFollowers.filter((p) => matches(p.name)));

  // Without the profile the lists come from the library, which holds private ones too.
  const playlistsArePublic = $derived(isOtherUser || Boolean(profileView?.publicPlaylists.length));

  const sections = $derived<{ id: ProfileTab; label: string; count: number | null }[]>([
    { id: "overview", label: "Genel", count: null },
    { id: "playlists", label: "Listeler", count: displayPublicPlaylists.length },
    {
      id: "following",
      label: "Takip Edilenler",
      count: profileView?.followingCount ?? displayFollowing.length,
    },
    {
      id: "followers",
      label: "Takipçiler",
      count: profileView?.followersCount ?? displayFollowers.length,
    },
  ]);

  const overviewEmpty = $derived(
    (isOtherUser || (topArtists.length === 0 && topTracks.length === 0)) &&
      displayPublicPlaylists.length === 0 &&
      displayFollowing.length === 0
  );

  async function loadProfile(force = false) {
    if (!spotifyStore.isAuthenticated) return;
    if (isOtherUser && cleanTargetUserId) {
      if (!memProfile || memUserId !== spotifyStore.user?.id) {
        void getUserProfileView(false)
          .then((own) => (ownFollowing = own?.following ?? []))
          .catch(() => {});
      }
      loading = true;
      profileError = null;
      profileView = null;
      void getUserProfileView(force, cleanTargetUserId)
        .then((pv) => {
          if (pv) profileView = pv;
        })
        .catch((err) => {
          profileError = errorMessage(err);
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
    profileError = null;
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
      .catch((err) => {
        profileError = errorMessage(err);
      })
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
      class="flex h-7 w-7 items-center justify-center rounded-full text-[#8e939f] transition-colors hover:bg-white/[0.08] hover:text-white"
      aria-label="Sola kaydır"
    >
      <Icon name="chevron-left" size={14} />
    </button>
    <button
      type="button"
      onclick={() => scrollRow(el, 1)}
      class="flex h-7 w-7 items-center justify-center rounded-full text-[#8e939f] transition-colors hover:bg-white/[0.08] hover:text-white"
      aria-label="Sağa kaydır"
    >
      <Icon name="chevron-right" size={14} />
    </button>
  </div>
{/snippet}

{#snippet sectionTitle(title: string, hint: string, section: ProfileTab | null)}
  <div class="min-w-0">
    <h2 class="text-[17px] font-bold tracking-tight text-[#eceef2]">{title}</h2>
    {#if hint}
      <p class="text-[11px] text-[#787d89]">{hint}</p>
    {/if}
  </div>
  {#if section}
    <button
      type="button"
      onclick={() => openSection(section)}
      class="shrink-0 text-[11.5px] font-medium text-[#8e939f] transition-colors hover:text-white"
    >
      Tümünü Gör
    </button>
  {/if}
{/snippet}

{#snippet personCard(person: ProfilePerson)}
  {@const hue = personHue(person.name)}
  <button
    type="button"
    onclick={() => openPerson(person)}
    class="spox-cv-card spox-cover-card group flex w-full min-w-0 flex-col items-center text-center"
  >
    <div class="aspect-square w-full max-w-36 overflow-hidden rounded-full">
      {#if person.imageUrl}
        <img
          src={cachedCoverUrl(person.imageUrl, 144)}
          alt=""
          loading="lazy"
          decoding="async"
          class="h-full w-full object-cover"
        />
      {:else}
        <div
          class="flex h-full w-full items-center justify-center text-4xl font-semibold text-[#eceef2]"
          style={`background: linear-gradient(135deg, hsla(${hue}, 55%, 45%, 0.45), hsla(${(hue + 32) % 360}, 50%, 35%, 0.25));`}
        >
          {person.name.slice(0, 1).toUpperCase()}
        </div>
      {/if}
    </div>
    <div class="mt-2.5 w-full truncate text-[12.5px] font-medium text-[#eceef2]">{person.name}</div>
    <div class="mt-0.5 text-[10.5px] text-[#7d828e]">{person.isArtist ? "Sanatçı" : "Kullanıcı"}</div>
  </button>
{/snippet}

{#snippet playlistCard(pl: PlaylistSummary)}
  <div
    role="button"
    tabindex="0"
    onclick={() => tabsStore.openPlaylistTab(pl)}
    onkeydown={(e) => {
      if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
        e.preventDefault();
        tabsStore.openPlaylistTab(pl);
      }
    }}
    class="spox-cv-card spox-cover-card group flex min-w-0 cursor-pointer flex-col text-left"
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
        class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#0d1014] opacity-0 shadow-lg transition-all duration-200 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 focus-visible:translate-y-0 focus-visible:opacity-100"
        title="Listeyi çal"
        aria-label="{pl.name} listesini çal"
      >
        <Icon name="play" size={15} />
      </button>
    </div>
    <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{pl.name}</div>
    <div class="mt-0.5 flex h-6 items-center justify-between gap-1.5">
      <span class="truncate text-[11px] text-[#7d828e]">
        {pl.trackCount > 0 ? `${pl.trackCount} parça` : pl.description || pl.ownerName}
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
            : 'bg-white/[0.06] text-[#b7bcc6] hover:bg-white/[0.1] hover:text-white'}"
          title={saved ? "Kitaplıktan kaldır" : "Kitaplığa ekle"}
          aria-label={saved ? "Kitaplıktan kaldır" : "Kitaplığa ekle"}
        >
          <Icon name={saved ? "check" : "plus"} size={12} />
        </button>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet filterField(placeholder: string)}
  <div
    class="flex w-56 items-center gap-2 rounded-xl bg-[#131418] px-3 py-1.5 ring-1 ring-white/[0.07] focus-within:ring-white/[0.18]"
  >
    <Icon name="search" size={13} class="text-[#727783]" />
    <input
      type="text"
      bind:value={listFilter}
      {placeholder}
      aria-label={placeholder}
      class="w-full bg-transparent text-xs text-[#eceef2] placeholder-[#656a75] outline-none"
    />
    {#if listFilter}
      <button
        type="button"
        onclick={() => (listFilter = "")}
        class="text-[#727783] hover:text-white"
        aria-label="Filtreyi temizle"
      >
        <Icon name="close" size={11} />
      </button>
    {/if}
  </div>
{/snippet}

{#snippet emptyNote(text: string, offerSearch: boolean)}
  <div class="flex flex-col items-center px-5 py-10 text-center">
    <p class="text-xs text-[#787d89]">{text}</p>
    {#if offerSearch}
      <button
        type="button"
        onclick={findPeople}
        class="mt-3 inline-flex items-center gap-1.5 rounded-xl bg-[#38d9e8]/15 px-3 py-1.5 text-xs font-medium text-[#5eead4] transition-colors hover:bg-[#38d9e8]/25"
      >
        <Icon name="search" size={12} />
        <span>Kişi Bul</span>
      </button>
    {/if}
  </div>
{/snippet}

{#snippet skeletonCards(count: number)}
  <div class={cardGrid} aria-hidden="true">
    {#each Array.from({ length: count }, (_, i) => i) as i (i)}
      <div class="aspect-square animate-pulse rounded-xl bg-white/[0.04]"></div>
    {/each}
  </div>
{/snippet}

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <!-- Hero -->
  <div class="spox-profile-hero relative {wallCovers.length > 0 ? 'min-h-64' : ''}">
    {#if wallCovers.length > 0}
      <div class="spox-cover-wall" aria-hidden="true">
        <div class="spox-cover-wall-rows">
          {#each WALL_ROWS as start, row (row)}
            <div class="flex gap-3" style={`margin-left: ${row % 2 ? -64 : 0}px`}>
              {#each wallCovers as _, i (i)}
                <img
                  src={cachedCoverUrl(wallCovers[(start + i) % wallCovers.length], 128)}
                  alt=""
                  decoding="async"
                  class="h-32 w-32 shrink-0 rounded-xl object-cover"
                />
              {/each}
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <div class="relative flex flex-wrap items-end gap-6">
      {#if avatarSrc}
        <img
          src={cachedCoverUrl(avatarSrc, 144)}
          alt={displayName}
          class="h-36 w-36 shrink-0 rounded-full object-cover shadow-2xl"
        />
      {:else}
        <div
          class="flex h-36 w-36 shrink-0 items-center justify-center rounded-full text-5xl font-semibold text-[#eceef2] shadow-2xl"
          style={`background: linear-gradient(135deg, hsla(${heroHue}, 60%, 48%, 0.55), hsla(${(heroHue + 40) % 360}, 55%, 36%, 0.3));`}
        >
          {displayName.slice(0, 1).toUpperCase()}
        </div>
      {/if}

      <div class="min-w-0 flex-1 basis-64">
        <div class="flex items-center gap-2 text-[11px] font-medium text-[#8e939f]">
          <span>{isOtherUser ? "Kullanıcı Profili" : "Profilin"}</span>
          {#if !isOtherUser && user?.product}
            <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10.5px] capitalize text-[#5eead4]">
              {user.product}
            </span>
          {/if}
        </div>
        <h1 class="spox-profile-name mt-1 truncate font-extrabold text-[#eceef2]" title={displayName}>
          {displayName}
        </h1>

        <div class="mt-4 flex flex-wrap items-center gap-2">
          {#if isOtherUser}
            <button
              type="button"
              disabled={userFollowBusy}
              onclick={() => void toggleFollowUser()}
              class="inline-flex h-8 items-center gap-1.5 rounded-xl px-3.5 text-xs font-medium transition-colors disabled:opacity-50 {isTargetUserFollowed
                ? 'bg-white/[0.08] text-[#eceef2] hover:bg-red-500/15 hover:text-red-300'
                : 'bg-[#eceef2] text-[#111214] hover:bg-white'}"
            >
              <Icon name={isTargetUserFollowed ? "check" : "plus"} size={13} />
              <span>{isTargetUserFollowed ? "Takip Ediliyor" : "Takip Et"}</span>
            </button>
          {:else}
            <button
              type="button"
              onclick={findPeople}
              class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-[#eceef2] px-3.5 text-xs font-medium text-[#111214] transition-colors hover:bg-white"
            >
              <Icon name="search" size={13} />
              <span>Kişi Bul</span>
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
              class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 text-xs text-[#d8dce3] transition-colors hover:bg-white/[0.1]"
            >
              <Icon name="link" size={13} />
              <span>Bağlantıyı Kopyala</span>
            </button>
          {/if}
          <button
            type="button"
            disabled={loading}
            onclick={() => void loadProfile(true)}
            class="flex h-8 w-8 items-center justify-center rounded-xl bg-white/[0.06] text-[#d8dce3] transition-colors hover:bg-white/[0.1] disabled:opacity-50"
            title="Yenile"
            aria-label="Profili yenile"
          >
            <Icon name="refresh" size={13} class={loading ? "animate-spin" : ""} />
          </button>
        </div>
      </div>
    </div>
  </div>

  {#if profileError && !(isOtherUser && !profileView)}
    <div class="mt-3 rounded-xl bg-red-500/10 px-3.5 py-2 text-xs text-red-300 ring-1 ring-red-500/20">
      Profil güncellenemedi: {profileError}
    </div>
  {/if}

  {#if isOtherUser && !profileView}
    <div class="mt-5">
      {#if profileError}
        <div class="px-5 py-10 text-center">
          <p class="text-[13px] font-medium text-[#eceef2]">Profil açılamadı</p>
          <p class="mx-auto mt-1 max-w-md text-xs text-[#7d828e]">{profileError}</p>
          <button
            type="button"
            onclick={() => void loadProfile(true)}
            class="mt-3 rounded-xl bg-white/[0.08] px-3 py-1.5 text-xs text-[#eceef2] transition-colors hover:bg-white/[0.1]"
          >
            Tekrar Dene
          </button>
        </div>
      {:else}
        {@render skeletonCards(8)}
      {/if}
    </div>
  {:else}
    <div
      class="mt-4 mb-5 flex flex-wrap gap-1 border-b border-white/[0.06]"
      role="tablist"
      aria-label="Profil bölümleri"
    >
      {#each sections as section (section.id)}
        {@const active = activeSection === section.id}
        <button
          type="button"
          role="tab"
          aria-selected={active}
          onclick={() => openSection(section.id)}
          class="-mb-px flex items-center gap-1.5 border-b-2 px-3 py-2.5 text-[12.5px] font-medium transition-colors {active
            ? 'border-[#38d9e8] text-[#eceef2]'
            : 'border-transparent text-[#8e939f] hover:text-white'}"
        >
          <span>{section.label}</span>
          {#if section.count !== null}
            <span class="text-[11px] tabular-nums text-[#7d828e]">{section.count.toLocaleString("tr-TR")}</span>
          {/if}
        </button>
      {/each}
    </div>

    {#if activeSection === "overview"}
      {#if overviewEmpty}
        {#if loading}
          {@render skeletonCards(8)}
        {:else}
          {@render emptyNote(
            isOtherUser ? "Bu profilde herkese açık bir şey yok." : "Profilinde gösterilecek bir şey yok.",
            !isOtherUser
          )}
        {/if}
      {/if}

      {#if !isOtherUser && topArtists.length > 0}
        <section class="mb-9">
          <div class="mb-3 flex items-center justify-between gap-2">
            {@render sectionTitle("Bu Ay En Çok Dinlediğin Sanatçılar", "Son 4 hafta", null)}
            {@render scrollArrows(topArtistsRowEl)}
          </div>
          <div
            bind:this={topArtistsRowEl}
            onwheel={(e) => handleRowWheel(e, topArtistsRowEl)}
            class="no-scrollbar -mt-1 -ml-px flex gap-5 overflow-x-auto scroll-smooth mr-[calc(-1*var(--page-x,0px))] pt-1 pl-px pr-8 pb-1"
          >
          {#each topArtists as artist (artist.id)}
            <button
              type="button"
              onclick={() =>
                tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
              class="spox-cv-card spox-cover-card group flex w-36 shrink-0 flex-col items-center text-center"
            >
              <div class="mb-2.5 aspect-square w-full overflow-hidden rounded-full bg-white/[0.05]">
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

      {#if !isOtherUser && topTracks.length > 0}
        <section class="mb-9">
          <div class="mb-3">
            {@render sectionTitle("Bu Ay En Çok Dinlediğin Şarkılar", "Son 4 hafta", null)}
          </div>
          <div class="-mx-2.5 space-y-0.5">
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

      {#if displayPublicPlaylists.length > 0}
        <section class="mb-9">
          <div class="mb-3 flex items-center justify-between gap-2">
            {@render sectionTitle(
              playlistsArePublic ? "Herkese Açık Listeler" : "Kitaplığındaki Listeler",
              "",
              displayPublicPlaylists.length > PREVIEW_COUNT ? "playlists" : null
            )}
          </div>
          <div class={cardGrid}>
            {#each displayPublicPlaylists.slice(0, PREVIEW_COUNT) as pl (pl.id)}
              {@render playlistCard(pl)}
            {/each}
          </div>
        </section>
      {/if}

      {#if displayFollowing.length > 0}
        <section class="mb-9">
          <div class="mb-3 flex items-center justify-between gap-2">
            {@render sectionTitle(
              "Takip Edilenler",
              "",
              displayFollowing.length > PREVIEW_COUNT ? "following" : null
            )}
          </div>
          <div class={cardGrid}>
            {#each displayFollowing.slice(0, PREVIEW_COUNT) as person (person.uri)}
              {@render personCard(person)}
            {/each}
          </div>
        </section>
      {/if}
    {:else if activeSection === "playlists"}
      <div class="mb-3.5 flex flex-wrap items-center justify-between gap-2">
        <span class="text-[11.5px] text-[#787d89]">
          {playlistsArePublic ? "Profilde görünen herkese açık listeler" : "Kitaplığındaki listeler"}
        </span>
        {@render filterField("Listelerde ara...")}
      </div>
      {#if shownPlaylists.length > 0}
        <div class={cardGrid}>
          {#each shownPlaylists as pl (pl.id)}
            {@render playlistCard(pl)}
          {/each}
        </div>
      {:else if loading}
        {@render skeletonCards(8)}
      {:else}
        {@render emptyNote(
          listFilter.trim() ? "Bu ada uyan liste yok." : "Herkese açık liste yok.",
          false
        )}
      {/if}
    {:else if activeSection === "following"}
      <div class="mb-3.5 flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap gap-1.5">
          {#each [
            { id: "all" as const, label: "Tümü", count: displayFollowing.length },
            { id: "users" as const, label: "Kullanıcılar", count: followingUsersCount },
            { id: "artists" as const, label: "Sanatçılar", count: followingArtistsCount },
          ] as option (option.id)}
            <button
              type="button"
              aria-pressed={followingFilter === option.id}
              onclick={() => (followingFilter = option.id)}
              class="rounded-full px-3 py-1 text-[11.5px] font-medium transition-colors {followingFilter ===
              option.id
                ? 'bg-[#eceef2] text-[#111214]'
                : 'bg-white/[0.06] text-[#c5c9d2] hover:bg-white/[0.1] hover:text-white'}"
            >
              {option.label} ({option.count})
            </button>
          {/each}
        </div>
        {@render filterField("Takip edilenlerde ara...")}
      </div>
      {#if shownFollowing.length > 0}
        <div class={cardGrid}>
          {#each shownFollowing as person (person.uri)}
            {@render personCard(person)}
          {/each}
        </div>
      {:else if loading}
        {@render skeletonCards(8)}
      {:else}
        {@render emptyNote(
          listFilter.trim() ? "Bu ada uyan kimse yok." : "Burada takip edilen kimse yok.",
          !isOtherUser
        )}
      {/if}
    {:else}
      <div class="mb-3.5 flex flex-wrap items-center justify-between gap-2">
        <span class="text-[11.5px] text-[#787d89]">
          {isOtherUser ? "Bu profili takip edenler" : "Seni takip edenler"}
        </span>
        {@render filterField("Takipçilerde ara...")}
      </div>
      {#if shownFollowers.length > 0}
        <div class={cardGrid}>
          {#each shownFollowers as person (person.uri)}
            {@render personCard(person)}
          {/each}
        </div>
      {:else if loading}
        {@render skeletonCards(8)}
      {:else}
        {@render emptyNote(
          listFilter.trim() ? "Bu ada uyan takipçi yok." : "Henüz takipçi yok.",
          false
        )}
      {/if}
    {/if}
  {/if}
</div>
