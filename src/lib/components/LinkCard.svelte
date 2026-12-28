<script lang="ts">
  import { t } from "../i18n";
  import {
    cachedCoverUrl,
    setAlbumSaved,
    setArtistFollowed,
    setPlaylistFollowed,
    setUserFollowed,
    type LinkTarget,
  } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    target: LinkTarget;
    /** Called after an action that leaves this card behind. */
    onDone?: () => void;
  }

  let { target, onDone }: Props = $props();

  const KIND_LABEL: Record<LinkTarget["kind"], string> = {
    track: t("Şarkı"),
    album: t("Albüm"),
    artist: t("Sanatçı"),
    playlist: t("Çalma Listesi"),
    user: t("Profil"),
    show: "Podcast",
    episode: t("Podcast Bölümü"),
  };

  let busy = $state(false);
  let saved = $state(false);

  const round = $derived(target.kind === "artist" || target.kind === "user");
  const playable = $derived(target.kind !== "user" && target.kind !== "show");
  const isSelf = $derived(target.kind === "user" && target.id === spotifyStore.user?.id);
  const inLibrary = $derived(
    saved ||
      (target.kind === "playlist" && spotifyStore.playlists.some((p) => p.id === target.id)) ||
      (target.kind === "track" && spotifyStore.isTrackLiked(target.id))
  );
  const saveLabel = $derived.by(() => {
    if (target.kind === "artist" || target.kind === "user") {
      return isSelf ? null : inLibrary ? t("Takip Ediliyor") : t("Takip Et");
    }
    if (target.kind === "track") return inLibrary ? t("Beğenildi") : t("Beğen");
    if (target.kind === "playlist" || target.kind === "album") {
      return inLibrary ? t("Kitaplığında") : t("Kitaplığa Ekle");
    }
    return null;
  });

  $effect(() => {
    void target.uri;
    saved = false;
  });

  function open() {
    if (target.playlist) tabsStore.openPlaylistTab(target.playlist);
    else if (target.kind === "album") tabsStore.openAlbumTab(target);
    else if (target.kind === "artist") tabsStore.openArtistTab(target);
    else if (target.kind === "user") tabsStore.openUserProfileTab(target);
    else if (target.show) {
      appState.showToOpen = target.show;
      tabsStore.openTab({ id: "podcasts", title: t("Podcastler"), kind: "podcasts" });
    } else if (target.track?.albumUri) {
      tabsStore.openAlbumTab({ uri: target.track.albumUri, name: target.track.albumName });
    } else return;
    onDone?.();
  }

  function play() {
    if (target.track) void spotifyStore.playTrack(target.track);
    else void spotifyStore.playContext(target.uri, false);
    onDone?.();
  }

  async function save() {
    if (busy || inLibrary) return;
    busy = true;
    try {
      if (target.kind === "playlist" && target.playlist) {
        await setPlaylistFollowed(target.id, true);
        spotifyStore.addPlaylistToList(target.playlist);
      } else if (target.kind === "track" && target.track) {
        await spotifyStore.toggleLikeTrack(target.track);
        return;
      } else if (target.kind === "album") {
        await setAlbumSaved(target.id, true);
      } else if (target.kind === "artist") {
        await setArtistFollowed(target.id, true);
      } else if (target.kind === "user") {
        await setUserFollowed(target.id, true);
      }
      saved = true;
      spotifyStore.showToast(
        target.kind === "artist" || target.kind === "user"
          ? t("{0} takip ediliyor", target.name)
          : t("\"{0}\" kitaplığına eklendi", target.name)
      );
    } catch (err) {
      spotifyStore.showToast(t("Eklenemedi: {0}", errorMessage(err)));
    } finally {
      busy = false;
    }
  }
</script>

<div class="flex flex-wrap items-center gap-4 rounded-2xl bg-white/[0.04] p-3.5 ring-1 ring-white/[0.07]">
  {#if target.imageUrl}
    <img
      src={cachedCoverUrl(target.imageUrl, 80)}
      alt=""
      class="h-20 w-20 shrink-0 object-cover {round ? 'rounded-full' : 'rounded-xl'}"
    />
  {:else}
    <div
      class="flex h-20 w-20 shrink-0 items-center justify-center bg-white/[0.06] text-[#7d828e] {round
        ? 'rounded-full'
        : 'rounded-xl'}"
    >
      <Icon name={target.kind === "user" ? "user" : "music"} size={26} />
    </div>
  {/if}

  <div class="min-w-0 flex-1 basis-48">
    <div class="text-[11px] font-medium text-[#7d828e]">{KIND_LABEL[target.kind]}</div>
    <div class="truncate text-[15px] font-semibold text-[#eceef2]">{target.name}</div>
    {#if target.subtitle}
      <div class="truncate text-xs text-[#8e939f]">{target.subtitle}</div>
    {/if}
    <div class="mt-2.5 flex flex-wrap items-center gap-1.5">
      {#if playable}
        <button
          type="button"
          onclick={play}
          class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-[#eceef2] px-3 text-xs font-medium text-[#111214] transition-opacity hover:opacity-90"
        >
          <Icon name="play" size={12} />
          <span>{t("Oynat")}</span>
        </button>
      {/if}
      {#if target.kind !== "episode"}
        <button
          type="button"
          onclick={open}
          class="inline-flex h-8 items-center rounded-xl bg-white/[0.08] px-3 text-xs font-medium text-[#eceef2] transition-colors hover:bg-white/[0.1]"
        >
          {target.kind === "track" ? t("Albümü Aç") : t("Aç")}
        </button>
      {/if}
      {#if saveLabel}
        <button
          type="button"
          disabled={busy || inLibrary}
          onclick={() => void save()}
          class="inline-flex h-8 items-center gap-1.5 rounded-xl px-3 text-xs font-medium transition-colors {inLibrary
            ? 'text-[#7d828e]'
            : 'bg-[#38d9e8]/15 text-[#5eead4] hover:bg-[#38d9e8]/25'}"
        >
          <Icon name={inLibrary ? "check" : "plus"} size={12} />
          <span>{saveLabel}</span>
        </button>
      {/if}
      {#if target.kind === "track" && target.track}
        <AddToPlaylistMenu tracks={[target.track]} />
      {/if}
    </div>
  </div>
</div>
