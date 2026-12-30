<script module lang="ts">
  import { itemMenu } from "../itemMenu.svelte";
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
  /// Counts photo changes, so that a late answer about an earlier one is ignored.
  let photoChanges = 0;
</script>

<script lang="ts">
  import { locale, onward, t } from "../i18n";
  import { songTime } from "../format";
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import {
    cachedCoverUrl,
    getFollowedArtists,
    getTopArtistsMonth,
    getTopTracksMonth,
    getUserProfileView,
    removeProfilePhoto,
    setPlaylistFollowed,
    setProfilePhoto,
    setUserFollowed,
    type ProfilePerson,
  } from "../ipc/commands";
  import { toCoverImage } from "../coverImage";
  import { errorMessage } from "../errorMessage";
  import { portal } from "../portal";
  import { appState } from "../stores/app.svelte";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import CoverWall from "./CoverWall.svelte";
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
      spotifyStore.showToast(next ? t("{0} takip ediliyor", displayName) : t("{0} takipten çıkarıldı", displayName));
    } catch (err) {
      userFollowedOverride = !next;
      spotifyStore.showToast(t("Takip güncellenemedi: {0}", errorMessage(err)));
    } finally {
      userFollowBusy = false;
    }
  }

  let photoInput = $state<HTMLInputElement | null>(null);
  let photoMenu = $state<{ x: number; y: number } | null>(null);
  let photoBusy = $state(false);

  function showOwnPhoto(imageUrl: string | null, keep: boolean) {
    if (memProfile) memProfile = { ...memProfile, imageUrl };
    if (!isOtherUser && profileView) profileView = { ...profileView, imageUrl };
    spotifyStore.setOwnAvatar(imageUrl, keep);
  }

  async function onPhotoPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    // Empty again, so that picking the same file twice still counts as a change.
    input.value = "";
    if (!file || photoBusy) return;
    const previous = avatarSrc;
    const account = spotifyStore.user?.id;
    photoBusy = true;
    try {
      const picture = await toCoverImage(file);
      await setProfilePhoto(picture);
      if (spotifyStore.user?.id !== account) return;
      // The picked picture stands in until Spotify hands out the new address.
      const change = ++photoChanges;
      showOwnPhoto(picture, false);
      spotifyStore.showToast(t("Profil fotoğrafın değişti"));
      setTimeout(() => void takePhotoAddress(change, previous, account), 4000);
    } catch (err) {
      spotifyStore.showToast(t("Fotoğraf değiştirilemedi: {0}", errorMessage(err)));
    } finally {
      photoBusy = false;
    }
  }

  async function takePhotoAddress(change: number, previous: string | null, account: string | undefined) {
    if (change !== photoChanges) return;
    const fresh = await getUserProfileView(true).catch(() => null);
    if (!fresh?.imageUrl || fresh.imageUrl === previous || change !== photoChanges) return;
    if (spotifyStore.user?.id === account) showOwnPhoto(fresh.imageUrl, true);
  }

  async function removePhoto() {
    photoMenu = null;
    if (photoBusy) return;
    const account = spotifyStore.user?.id;
    photoBusy = true;
    try {
      await removeProfilePhoto();
      photoChanges += 1;
      if (spotifyStore.user?.id !== account) return;
      showOwnPhoto(null, true);
      spotifyStore.showToast(t("Profil fotoğrafın kaldırıldı"));
    } catch (err) {
      spotifyStore.showToast(t("Fotoğraf kaldırılamadı: {0}", errorMessage(err)));
    } finally {
      photoBusy = false;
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
        spotifyStore.showToast(t("\"{0}\" kitaplıktan kaldırıldı", pl.name));
      } else {
        playlistEdits.show(pl);
        spotifyStore.showToast(t("\"{0}\" kitaplığına eklendi", pl.name));
      }
    } catch (err) {
      spotifyStore.showToast(t("Liste güncellenemedi: {0}", errorMessage(err)));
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
      ? (profileView?.name ?? name ?? (profileError ? cleanTargetUserId : t("Spotify Kullanıcısı")))
      : (profileView?.name ?? user?.displayName ?? t("Spotify Kullanıcısı"))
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
  const PHOTO_MENU_ITEM =
    "flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft transition-colors hover:bg-white/[0.07]";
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
    tabsStore.openTab({ id: "search", title: t("Keşfet & Ara"), kind: "search" });
  }

  const matches = (text: string) =>
    text.toLocaleLowerCase(locale).includes(listFilter.trim().toLocaleLowerCase("tr"));
  const shownPlaylists = $derived(displayPublicPlaylists.filter((p) => matches(p.name)));
  const shownFollowing = $derived(filteredFollowing.filter((p) => matches(p.name)));
  const shownFollowers = $derived(displayFollowers.filter((p) => matches(p.name)));

  // Without the profile the lists come from the library, which holds private ones too.
  const playlistsArePublic = $derived(isOtherUser || Boolean(profileView?.publicPlaylists.length));

  const sections = $derived<{ id: ProfileTab; label: string; count: number | null }[]>([
    { id: "overview", label: t("Genel"), count: null },
    { id: "playlists", label: t("Listeler"), count: displayPublicPlaylists.length },
    {
      id: "following",
      label: t("Takip Edilenler"),
      count: profileView?.followingCount ?? displayFollowing.length,
    },
    {
      id: "followers",
      label: t("Takipçiler"),
      count: profileView?.followersCount ?? displayFollowers.length,
    },
  ]);

  const overviewEmpty = $derived(
    (isOtherUser || (topArtists.length === 0 && topTracks.length === 0)) &&
      displayPublicPlaylists.length === 0 &&
      displayFollowing.length === 0 &&
      displayFollowers.length === 0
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
    el.scrollBy({ left: dir * onward * step, behavior: "smooth" });
  }

  function handleRowWheel(e: WheelEvent, el: HTMLDivElement | null) {
    if (!el) return;
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    if (e.shiftKey && e.deltaY !== 0) {
      e.preventDefault();
      el.scrollLeft += e.deltaY * onward;
    }
  }

</script>

{#snippet scrollArrows(el: HTMLDivElement | null)}
  <div class="flex items-center gap-1">
    <button
      type="button"
      onclick={() => scrollRow(el, -1)}
      class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
      aria-label={t("Sola kaydır")}
    >
      <Icon name="chevron-left" size={14} />
    </button>
    <button
      type="button"
      onclick={() => scrollRow(el, 1)}
      class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
      aria-label={t("Sağa kaydır")}
    >
      <Icon name="chevron-right" size={14} />
    </button>
  </div>
{/snippet}

{#snippet sectionTitle(title: string, hint: string, section: ProfileTab | null)}
  <div class="min-w-0">
    <h2 class="text-[17px] font-bold tracking-tight text-ink">{title}</h2>
    {#if hint}
      <p class="text-[11px] text-muted">{hint}</p>
    {/if}
  </div>
  {#if section}
    <button
      type="button"
      onclick={() => openSection(section)}
      class="shrink-0 text-[11.5px] font-medium text-mid transition-colors hover:text-white"
    >
      {t("Tümünü Gör")}
    </button>
  {/if}
{/snippet}

{#snippet personCard(person: ProfilePerson)}
  {@const hue = personHue(person.name)}
  <button
    type="button"
    onclick={() => openPerson(person)}
    oncontextmenu={(e) => itemMenu.show(e, { kind: person.isArtist ? "artist" : "user", uri: person.uri, name: person.name })}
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
          class="flex h-full w-full items-center justify-center text-4xl font-semibold text-ink"
          style={`background: linear-gradient(135deg, hsla(${hue}, 55%, 45%, 0.45), hsla(${(hue + 32) % 360}, 50%, 35%, 0.25));`}
        >
          {person.name.slice(0, 1).toUpperCase()}
        </div>
      {/if}
    </div>
    <div dir="auto" class="mt-2.5 w-full truncate text-[12.5px] font-medium text-ink">{person.name}</div>
    <div class="mt-0.5 text-[10.5px] text-muted">{person.isArtist ? t("Sanatçı") : t("Kullanıcı")}</div>
  </button>
{/snippet}

{#snippet playlistCard(pl: PlaylistSummary)}
  <div
    role="button"
    tabindex="0"
    onclick={() => tabsStore.openPlaylistTab(pl)}
    oncontextmenu={(e) => itemMenu.show(e, { ...pl, kind: "playlist" })}
    onkeydown={(e) => {
      if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
        e.preventDefault();
        tabsStore.openPlaylistTab(pl);
      }
    }}
    class="spox-cv-card spox-cover-card group flex min-w-0 cursor-pointer flex-col text-start"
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
        class="absolute end-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-200 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 focus-visible:translate-y-0 focus-visible:opacity-100"
        title={t("Listeyi çal")}
        aria-label={t("{0} listesini çal", pl.name)}
      >
        <Icon name="play" size={15} />
      </button>
    </div>
    <div dir="auto" class="truncate text-[12.5px] font-medium text-ink">{pl.name}</div>
    <div class="mt-0.5 flex h-6 items-center justify-between gap-1.5">
      <span dir="auto" class="truncate text-[11px] text-muted">
        {pl.trackCount > 0 ? t("{0} parça", pl.trackCount) : pl.description || pl.ownerName}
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
            ? 'bg-accent/18 text-accent-soft hover:bg-red-500/15 hover:text-red-300'
            : 'bg-white/[0.06] text-dim hover:bg-white/[0.1] hover:text-white'}"
          title={saved ? t("Kitaplıktan kaldır") : t("Kitaplığa ekle")}
          aria-label={saved ? t("Kitaplıktan kaldır") : t("Kitaplığa ekle")}
        >
          <Icon name={saved ? "check" : "plus"} size={12} />
        </button>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet filterField(placeholder: string)}
  <div
    class="flex w-56 items-center gap-2 rounded-xl bg-panel px-3 py-1.5 ring-1 ring-white/[0.07] focus-within:ring-white/[0.18]"
  >
    <Icon name="search" size={13} class="text-muted" />
    <input
      type="text"
      bind:value={listFilter}
      {placeholder}
      aria-label={placeholder}
      class="w-full bg-transparent text-xs text-ink placeholder-faint outline-none"
    />
    {#if listFilter}
      <button
        type="button"
        onclick={() => (listFilter = "")}
        class="text-muted hover:text-white"
        aria-label={t("Filtreyi temizle")}
      >
        <Icon name="close" size={11} />
      </button>
    {/if}
  </div>
{/snippet}

{#snippet emptyNote(text: string, offerSearch: boolean)}
  <div class="flex flex-col items-center px-5 py-10 text-center">
    <p class="text-xs text-muted">{text}</p>
    {#if offerSearch}
      <button
        type="button"
        onclick={findPeople}
        class="mt-3 inline-flex items-center gap-1.5 rounded-xl bg-accent/15 px-3 py-1.5 text-xs font-medium text-accent-soft transition-colors hover:bg-accent/25"
      >
        <Icon name="search" size={12} />
        <span>{t("Kişi Bul")}</span>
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

{#snippet avatar()}
  {#if avatarSrc}
    <img
      src={cachedCoverUrl(avatarSrc, 144)}
      alt={displayName}
      class="h-36 w-36 shrink-0 rounded-full object-cover shadow-2xl"
    />
  {:else}
    <div
      class="flex h-36 w-36 shrink-0 items-center justify-center rounded-full text-5xl font-semibold text-ink shadow-2xl"
      style={`background: linear-gradient(135deg, hsla(${heroHue}, 60%, 48%, 0.55), hsla(${(heroHue + 40) % 360}, 55%, 36%, 0.3));`}
    >
      {displayName.slice(0, 1).toUpperCase()}
    </div>
  {/if}
{/snippet}

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape") photoMenu = null;
  }}
/>

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <!-- Hero -->
  <div class="spox-profile-hero relative {wallCovers.length > 0 ? 'min-h-64' : ''}">
    {#if wallCovers.length > 0}
      <CoverWall covers={wallCovers} />
    {/if}

    <div class="relative flex flex-wrap items-end gap-6">
      {#if isOtherUser || !user}
        {@render avatar()}
      {:else}
        <div class="shrink-0">
          <button
            type="button"
            disabled={photoBusy}
            onclick={(e) => {
              if (!avatarSrc) return photoInput?.click();
              const box = e.currentTarget.getBoundingClientRect();
              photoMenu = { x: box.left, y: box.bottom + 8 };
            }}
            aria-haspopup={avatarSrc ? "menu" : undefined}
            aria-expanded={avatarSrc ? photoMenu !== null : undefined}
            aria-label={avatarSrc ? t("Profil fotoğrafını değiştir") : t("Profil fotoğrafı ekle")}
            class="group relative block rounded-full outline-none focus-visible:ring-2 focus-visible:ring-accent"
          >
            {@render avatar()}
            <span
              class="absolute inset-0 flex flex-col items-center justify-center gap-1.5 rounded-full text-xs font-medium transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100 {photoBusy ||
              photoMenu
                ? 'opacity-100'
                : 'opacity-0'}"
              style="background: rgba(0, 0, 0, 0.55); color: #fff;"
            >
              <Icon name={photoBusy ? "refresh" : "image"} size={20} class={photoBusy ? "animate-spin" : ""} />
              <span>{photoBusy ? t("Kaydediliyor") : avatarSrc ? t("Değiştir") : t("Fotoğraf ekle")}</span>
            </span>
          </button>
          {#if photoMenu}
            <button
              use:portal
              type="button"
              class="fixed inset-0 z-40 cursor-default"
              aria-label={t("Menüyü kapat")}
              tabindex="-1"
              onclick={() => (photoMenu = null)}
            ></button>
            <div
              use:portal
              role="menu"
              in:fly={{ y: -4, duration: 120 }}
              style="left: {Math.min(photoMenu.x, window.innerWidth - 216)}px; top: {Math.max(
                8,
                Math.min(photoMenu.y, window.innerHeight - 92)
              )}px;"
              class="fixed z-50 w-52 rounded-2xl bg-raised p-1.5 text-[12.5px] shadow-[0_18px_48px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
            >
              <button
                type="button"
                role="menuitem"
                onclick={() => {
                  photoMenu = null;
                  photoInput?.click();
                }}
                class={PHOTO_MENU_ITEM}
              >
                <Icon name="image" size={13} />
                <span>{t("Yeni fotoğraf seç")}</span>
              </button>
              <button type="button" role="menuitem" onclick={() => void removePhoto()} class={PHOTO_MENU_ITEM}>
                <Icon name="close" size={13} />
                <span>{t("Fotoğrafı kaldır")}</span>
              </button>
            </div>
          {/if}
          <input bind:this={photoInput} type="file" accept="image/*" onchange={onPhotoPicked} class="hidden" />
        </div>
      {/if}

      <div class="min-w-0 flex-1 basis-64">
        <div class="flex items-center gap-2 text-[11px] font-medium text-mid">
          <span>{isOtherUser ? t("Kullanıcı Profili") : t("Profilin")}</span>
          {#if !isOtherUser && user?.product}
            <span class="rounded-full bg-accent/15 px-2 py-0.5 text-[10.5px] capitalize text-accent-soft">
              {user.product}
            </span>
          {/if}
        </div>
        <h1 dir="auto" class="spox-profile-name mt-1 truncate font-extrabold text-ink" title={displayName}>
          {displayName}
        </h1>

        <div class="mt-4 flex flex-wrap items-center gap-2">
          {#if isOtherUser}
            <button
              type="button"
              disabled={userFollowBusy}
              onclick={() => void toggleFollowUser()}
              class="inline-flex h-8 items-center gap-1.5 rounded-xl px-3.5 text-xs font-medium transition-colors disabled:opacity-50 {isTargetUserFollowed
                ? 'bg-white/[0.08] text-ink hover:bg-red-500/15 hover:text-red-300'
                : 'bg-ink text-inverse hover:bg-white'}"
            >
              <Icon name={isTargetUserFollowed ? "check" : "plus"} size={13} />
              <span>{isTargetUserFollowed ? t("Takip Ediliyor") : t("Takip Et")}</span>
            </button>
          {:else}
            <button
              type="button"
              onclick={findPeople}
              class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-ink px-3.5 text-xs font-medium text-inverse transition-colors hover:bg-white"
            >
              <Icon name="search" size={13} />
              <span>{t("Kişi Bul")}</span>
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
                  .then(() => spotifyStore.showToast(t("Profil bağlantısı kopyalandı")));
              }}
              class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 text-xs text-soft transition-colors hover:bg-white/[0.1]"
            >
              <Icon name="link" size={13} />
              <span>{t("Bağlantıyı Kopyala")}</span>
            </button>
          {/if}
          <button
            type="button"
            disabled={loading}
            onclick={() => void loadProfile(true)}
            class="flex h-8 w-8 items-center justify-center rounded-xl bg-white/[0.06] text-soft transition-colors hover:bg-white/[0.1] disabled:opacity-50"
            title={t("Yenile")}
            aria-label={t("Profili yenile")}
          >
            <Icon name="refresh" size={13} class={loading ? "animate-spin" : ""} />
          </button>
        </div>
      </div>
    </div>
  </div>

  {#if profileError && !(isOtherUser && !profileView)}
    <div class="mt-3 rounded-xl bg-red-500/10 px-3.5 py-2 text-xs text-red-300 ring-1 ring-red-500/20">
      {t("Profil güncellenemedi: {0}", profileError)}
    </div>
  {/if}

  {#if isOtherUser && !profileView}
    <div class="mt-5">
      {#if profileError}
        <div class="px-5 py-10 text-center">
          <p class="text-[13px] font-medium text-ink">{t("Profil açılamadı")}</p>
          <p class="mx-auto mt-1 max-w-md text-xs text-muted">{profileError}</p>
          <button
            type="button"
            onclick={() => void loadProfile(true)}
            class="mt-3 rounded-xl bg-white/[0.08] px-3 py-1.5 text-xs text-ink transition-colors hover:bg-white/[0.1]"
          >
            {t("Tekrar Dene")}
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
      aria-label={t("Profil bölümleri")}
    >
      {#each sections as section (section.id)}
        {@const active = activeSection === section.id}
        <button
          type="button"
          role="tab"
          aria-selected={active}
          onclick={() => openSection(section.id)}
          class="-mb-px flex items-center gap-1.5 border-b-2 px-3 py-2.5 text-[12.5px] font-medium transition-colors {active
            ? 'border-accent text-ink'
            : 'border-transparent text-mid hover:text-white'}"
        >
          <span>{section.label}</span>
          {#if section.count !== null}
            <span class="text-[11px] tabular-nums text-muted">{section.count.toLocaleString(locale)}</span>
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
            isOtherUser ? t("Bu profilde herkese açık bir şey yok.") : t("Profilinde gösterilecek bir şey yok."),
            !isOtherUser
          )}
        {/if}
      {/if}

      {#if !isOtherUser && topArtists.length > 0}
        <section class="mb-9">
          <div class="mb-3 flex items-center justify-between gap-2">
            {@render sectionTitle(t("Bu Ay En Çok Dinlediğin Sanatçılar"), t("Son 4 hafta"), null)}
            {@render scrollArrows(topArtistsRowEl)}
          </div>
          <div
            bind:this={topArtistsRowEl}
            onwheel={(e) => handleRowWheel(e, topArtistsRowEl)}
            class="no-scrollbar -mt-1 -ml-px flex gap-5 overflow-x-auto scroll-smooth me-[calc(-1*var(--page-x,0px))] pt-1 pl-px pe-8 pb-1"
          >
          {#each topArtists as artist (artist.id)}
            <button
              type="button"
              onclick={() =>
                tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "artist", uri: artist.uri, name: artist.name })}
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
                  <div class="flex h-full w-full items-center justify-center text-faint">
                    <Icon name="music" size={24} />
                  </div>
                {/if}
              </div>
              <div dir="auto" class="w-full truncate text-[12.5px] font-medium text-ink">{artist.name}</div>
              <div class="mt-0.5 text-[10.5px] text-muted">{t("Sanatçı")}</div>
            </button>
          {/each}
          </div>
        </section>
      {/if}

      {#if !isOtherUser && topTracks.length > 0}
        <section class="mb-9">
          <div class="mb-3">
            {@render sectionTitle(t("Bu Ay En Çok Dinlediğin Şarkılar"), t("Son 4 hafta"), null)}
          </div>
          <div class="-mx-2.5 space-y-0.5">
          {#each topTracks as track, idx (track.id + ":" + idx)}
            {@const active = spotifyStore.playback?.track?.uri === track.uri}
            {@const liked = spotifyStore.isTrackLiked(track.id)}
            <div class="spox-cv-row group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 transition-colors hover:bg-white/[0.05]">
              <button
                type="button"
                onclick={() => void spotifyStore.playTrack(track, undefined, 0, topTracks)}
                oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track })}
                class="flex min-w-0 flex-1 items-center gap-3 text-start"
              >
                <span class="w-5 text-end text-xs tabular-nums text-faint">{idx + 1}</span>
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
                    <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-faint">
                      <Icon name="music" size={14} />
                    </div>
                  {/if}
                {/if}
                <div class="min-w-0 flex-1">
                  <div dir="auto" class="truncate text-[13px] font-medium {active ? 'text-accent' : 'text-ink'}">
                    {track.name}
                  </div>
                  <div dir="auto" class="truncate text-[11.5px] text-muted">{track.artists.join(", ")}</div>
                </div>
              </button>
              <span dir="auto" class="hidden max-w-44 truncate text-xs text-muted md:inline">
                {track.albumName}
              </span>
              <div class="flex shrink-0 items-center gap-1">
                <AddToPlaylistMenu
                  tracks={[track]}
                  position="up"
                  triggerClass="opacity-0 group-hover:opacity-100"
                />
                <button
                  type="button"
                  onclick={() => void spotifyStore.toggleLikeTrack(track)}
                  class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors {liked
                    ? 'text-accent'
                    : 'text-muted opacity-0 group-hover:opacity-100 hover:text-white'}"
                  title={liked ? t("Beğenilenlerden çıkar") : t("Beğen")}
                  aria-label={t("Beğen")}
                >
                  <Icon name={liked ? "heart-filled" : "heart"} size={14} />
                </button>
              </div>
              <span class="w-10 text-end text-xs tabular-nums text-faint">
                {songTime(track.durationMs)}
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
              playlistsArePublic ? t("Herkese Açık Listeler") : t("Kitaplığındaki Listeler"),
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
              t("Takip Edilenler"),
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

      {#if displayFollowers.length > 0}
        <section class="mb-9">
          <div class="mb-3 flex items-center justify-between gap-2">
            {@render sectionTitle(
              t("Takipçiler"),
              "",
              displayFollowers.length > PREVIEW_COUNT ? "followers" : null
            )}
          </div>
          <div class={cardGrid}>
            {#each displayFollowers.slice(0, PREVIEW_COUNT) as person (person.uri)}
              {@render personCard(person)}
            {/each}
          </div>
        </section>
      {/if}
    {:else if activeSection === "playlists"}
      <div class="mb-3.5 flex flex-wrap items-center justify-between gap-2">
        <span class="text-[11.5px] text-muted">
          {playlistsArePublic ? t("Profilde görünen herkese açık listeler") : t("Kitaplığındaki listeler")}
        </span>
        {@render filterField(t("Listelerde ara..."))}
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
          listFilter.trim() ? t("Bu ada uyan liste yok.") : t("Herkese açık liste yok."),
          false
        )}
      {/if}
    {:else if activeSection === "following"}
      <div class="mb-3.5 flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap gap-1.5">
          {#each [
            { id: "all" as const, label: t("Tümü"), count: displayFollowing.length },
            { id: "users" as const, label: t("Kullanıcılar"), count: followingUsersCount },
            { id: "artists" as const, label: t("Sanatçılar"), count: followingArtistsCount },
          ] as option (option.id)}
            <button
              type="button"
              aria-pressed={followingFilter === option.id}
              onclick={() => (followingFilter = option.id)}
              class="rounded-full px-3 py-1 text-[11.5px] font-medium transition-colors {followingFilter ===
              option.id
                ? 'bg-ink text-inverse'
                : 'bg-white/[0.06] text-dim hover:bg-white/[0.1] hover:text-white'}"
            >
              {option.label} ({option.count})
            </button>
          {/each}
        </div>
        {@render filterField(t("Takip edilenlerde ara..."))}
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
          listFilter.trim() ? t("Bu ada uyan kimse yok.") : t("Burada takip edilen kimse yok."),
          !isOtherUser
        )}
      {/if}
    {:else}
      <div class="mb-3.5 flex flex-wrap items-center justify-between gap-2">
        <span class="text-[11.5px] text-muted">
          {isOtherUser ? t("Bu profili takip edenler") : t("Seni takip edenler")}
        </span>
        {@render filterField(t("Takipçilerde ara..."))}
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
          listFilter.trim() ? t("Bu ada uyan takipçi yok.") : t("Henüz takipçi yok."),
          false
        )}
      {/if}
    {/if}
  {/if}
</div>
