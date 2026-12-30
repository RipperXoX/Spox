<script lang="ts">
  import { t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { blockedStore } from "../stores/blocked.svelte";
  import BlockItems from "./BlockItems.svelte";
  import Icon from "./Icon.svelte";
  import PlayTimesItem from "./PlayTimesItem.svelte";

  type IconName = import("svelte").ComponentProps<typeof Icon>["name"];

  const ROW = "flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start hover:bg-white/[0.07]";

  let width = $state(0);
  let height = $state(0);
  let showPlaylists = $state(false);

  const menu = $derived(itemMenu.open);

  $effect(() => {
    if (!menu) return;
    showPlaylists = false;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      itemMenu.close();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  /** The menu closes last, because what it was opened on is gone with it. */
  function run(action: () => void) {
    action();
    itemMenu.close();
  }

  function visit(action: () => void) {
    const onLeave = menu?.onLeave;
    run(action);
    onLeave?.();
  }

  const linkOf = (uri: string) => `https://open.spotify.com/${uri.split(":").slice(1).join("/")}`;
</script>

{#snippet row(icon: IconName, label: string, action: () => void, look = "text-soft")}
  <button type="button" role="menuitem" onclick={action} class="{ROW} {look}">
    <Icon name={icon} size={13} />
    <span dir="auto" class="min-w-0 truncate">{label}</span>
  </button>
{/snippet}

{#if menu}
  {@const target = menu.target}
  <div
    class="fixed inset-0 z-[70]"
    role="presentation"
    onclick={() => itemMenu.close()}
    oncontextmenu={(e) => {
      e.preventDefault();
      itemMenu.close();
    }}
  >
    <div
      class="fixed max-h-[calc(100vh-24px)] w-56 overflow-y-auto rounded-2xl bg-raised p-1.5 text-[12.5px] shadow-[0_16px_44px_rgba(0,0,0,0.55)] ring-1 ring-white/[0.08]"
      bind:offsetWidth={width}
      bind:offsetHeight={height}
      style="left: {Math.max(12, Math.min(menu.x, window.innerWidth - width - 12))}px; top: {Math.max(
        12,
        Math.min(menu.y, window.innerHeight - height - 12)
      )}px;"
      role="menu"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={() => {}}
    >
      <div dir="auto" class="truncate px-2.5 py-1.5 text-[11px] font-medium text-muted">
        {target.kind === "track" ? target.track.name : target.name}
      </div>

      {#if target.kind === "track"}
        {@const track = target.track}
        {@const liked = spotifyStore.isTrackLiked(track.id)}
        {@const play = menu.play ?? (() => void spotifyStore.playTrack(track))}
        {@render row("play", t("Oynat"), () => run(play), "text-ink")}
        {@render row("next", t("Sıradaki Çal"), () => run(() => void spotifyStore.enqueueTracks([track], { first: true })))}
        {@render row("queue", t("Sıraya Ekle"), () => run(() => void spotifyStore.enqueueTracks([track])))}
        <PlayTimesItem {track} onDone={() => itemMenu.close()} />
        {@render row("podcast", t("Şarkı Radyosuna Git"), () =>
          run(() => void spotifyStore.startRadioForSeed(track.uri, track.name)))}
        {@render row(
          liked ? "heart-filled" : "heart",
          liked ? t("Beğenilenlerden Çıkar") : t("Beğenilenlere Ekle"),
          () => run(() => void spotifyStore.likeTracks([track], !liked)),
          liked ? "text-ok" : "text-soft"
        )}
        <button
          type="button"
          role="menuitem"
          aria-expanded={showPlaylists}
          onclick={() => (showPlaylists = !showPlaylists)}
          class="{ROW} text-soft"
        >
          <Icon name="list-plus" size={13} />
          <span class="flex-1">{t("Çalma Listesine Ekle")}</span>
          <Icon name="chevron-down" size={12} class={showPlaylists ? "rotate-180" : ""} />
        </button>
        {#if showPlaylists}
          <div class="my-1 max-h-40 space-y-0.5 overflow-y-auto rounded-xl bg-black/20 p-1">
            {#each spotifyStore.editablePlaylists as pl (pl.id)}
              <button
                type="button"
                onclick={() => run(() => void playlistEdits.addSongs(pl.id, pl.name, [track]))}
                dir="auto"
                class="block w-full truncate rounded-lg px-2 py-1.5 text-start text-[11.5px] text-dim hover:bg-white/[0.08] hover:text-white"
              >
                {pl.name}
              </button>
            {/each}
          </div>
        {/if}
        {#if !downloadsStore.isTrackDownloaded(track.id)}
          {@render row("download", t("İndir (Önbelleğe Al)"), () => run(() => void downloadsStore.downloadTrack(track)))}
        {/if}

        <div class="my-1 h-px bg-white/[0.06]"></div>
        {#each track.artistUris ?? [] as uri, i (uri)}
          {@const name = track.artists[i] ?? t("Sanatçı")}
          {@render row("user", track.artistUris?.length === 1 ? t("Sanatçıya Git") : name, () =>
            visit(() => tabsStore.openArtistTab({ uri, name })))}
        {/each}
        {#if track.albumUri}
          {@const uri = track.albumUri}
          {@render row("disc", t("Albüme Git"), () =>
            visit(() => tabsStore.openAlbumTab({ uri, name: track.albumName })))}
        {/if}
        {@render row("link", t("Spotify Bağlantısını Kopyala"), () =>
          run(() => void spotifyStore.copyShareLink(linkOf(track.uri), t("Şarkı"))))}
        <BlockItems {track} onDone={() => itemMenu.close()} />
      {:else}
        {#if target.kind === "user"}
          {@render row("user", t("Profili Aç"), () =>
            visit(() => tabsStore.openUserProfileTab({ id: target.uri, name: target.name })), "text-ink")}
        {:else}
          {@render row("play", t("Oynat"), () => run(() => void spotifyStore.playContext(target.uri, false)), "text-ink")}
          {#if target.kind === "artist"}
            {@render row("podcast", t("Sanatçı Radyosunu Başlat"), () =>
              run(() => void spotifyStore.startRadioForSeed(target.uri, target.name)))}
            {@render row("user", t("Sanatçıya Git"), () => visit(() => tabsStore.openArtistTab(target)))}
          {:else}
            {@render row("shuffle", t("Karışık Çal"), () => run(() => void spotifyStore.playContext(target.uri, true)))}
            {#if target.kind === "playlist"}
              {@render row("queue", t("Sıraya Ekle"), () =>
                run(() => void spotifyStore.enqueuePlaylist(target.id, target.uri)))}
              {@render row("music", t("Listeye Git"), () => visit(() => tabsStore.openPlaylistTab(target)))}
            {:else}
              {@render row("disc", t("Albüme Git"), () => visit(() => tabsStore.openAlbumTab(target)))}
            {/if}
          {/if}
        {/if}
        {@render row("link", t("Spotify Bağlantısını Kopyala"), () =>
          run(() => void spotifyStore.copyShareLink(linkOf(target.uri), target.name)))}
        {#if target.kind === "artist"}
          {@const artist = { uri: target.uri, name: target.name, imageUrl: null }}
          {@render row("block", blockedStore.has(target.uri) ? t("Engeli Kaldır") : t("Bu Sanatçıyı Çalma"), () =>
            run(() => void blockedStore.toggle(artist)))}
        {/if}
      {/if}

      {#if menu.remove}
        {@const remove = menu.remove}
        <div class="my-1 h-px bg-white/[0.06]"></div>
        {@render row("close", remove.label, () => run(remove.run), "text-red-300/90")}
      {/if}
    </div>
  </div>
{/if}
