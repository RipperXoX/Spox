<script lang="ts">
  import { t } from "../i18n";
  import { percentOf } from "../blendTaste";
  import { cachedCoverUrl, type PlaylistSummary } from "../ipc/commands";
  import { itemMenu } from "../itemMenu.svelte";
  import { blends } from "../stores/blends.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Faces from "./Faces.svelte";
  import Icon from "./Icon.svelte";
  import PlayingBars from "./PlayingBars.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";

  let { playlist }: { playlist: PlaylistSummary } = $props();

  const blend = $derived(blends.of(playlist.id));
  const percent = $derived(percentOf(blend?.taste));
  const playing = $derived(spotifyStore.isFrom(playlist.uri));
  const ownCover = $derived(blends.coverOf(playlist.id));

  $effect(() => blends.meet(playlist.id));
</script>

<div
  role="button"
  tabindex="0"
  onclick={() => tabsStore.openPlaylistTab(playlist)}
  oncontextmenu={(e) => itemMenu.show(e, { ...playlist, kind: "playlist" })}
  onkeydown={(e) => e.target === e.currentTarget && e.key === "Enter" && tabsStore.openPlaylistTab(playlist)}
  class="spox-cover-card group flex w-40 shrink-0 cursor-pointer flex-col text-start sm:w-44"
>
  <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-2xl">
    {#if blend && !ownCover}
      <!-- The colours are those of the cover that Spotify made. -->
      <div class="absolute inset-0" style="background: #14161f">
        {#if playlist.imageUrl}
          <img
            src={cachedCoverUrl(playlist.imageUrl, 60)}
            alt=""
            class="h-full w-full scale-150 object-cover opacity-80 blur-2xl"
          />
        {/if}
      </div>
      <div
        class="absolute inset-0 flex items-center justify-center pb-3 transition-transform duration-300 ease-out group-hover:scale-105"
      >
        <Faces people={blend.members} size={blend.members.length > 2 ? 62 : 82} most={3} />
      </div>
    {:else}
      <PlaylistCover
        playlistId={playlist.id}
        imageUrl={playlist.imageUrl}
        alt={playlist.name}
        sizeClass="h-full w-full"
        roundedClass="rounded-2xl"
        iconSize={26}
      />
    {/if}
    {#if percent !== null}
      <span
        class="absolute bottom-2.5 start-2.5 flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[12px] font-bold tabular-nums backdrop-blur-md"
        style="background: rgba(0, 0, 0, 0.5); color: #fff"
        title={t("%{0} uyum", percent)}
      >
        <span class="flex" style="color: #f472b6"><Icon name="heart-filled" size={11} /></span>
        {t("%{0}", percent)}
      </span>
    {/if}
    <button
      type="button"
      onclick={(e) => {
        e.stopPropagation();
        void spotifyStore.playOrPauseContext(playlist.uri);
      }}
      class="absolute end-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 focus-visible:translate-y-0 focus-visible:opacity-100"
      title={playing && spotifyStore.playback?.isPlaying ? t("Duraklat") : t("Hemen Oynat")}
      aria-label={t("{0} oynat", playlist.name)}
    >
      <Icon name={playing && spotifyStore.playback?.isPlaying ? "pause" : "play"} size={14} />
    </button>
  </div>
  <div class="flex w-full min-w-0 items-center gap-1.5 text-[13px] font-medium {playing ? 'text-ok' : 'text-ink'}">
    {#if playing}<PlayingBars />{/if}
    <span dir="auto" class="truncate">{playlist.name}</span>
  </div>
  <div dir="auto" class="mt-0.5 truncate text-[11px] text-muted">
    {blend && blend.members.length > 2 ? t("{0} kişilik Blend", blend.members.length) : t("Her gün yenilenir")}
  </div>
</div>
