<script lang="ts">
  import { t } from "../i18n";
  import { cachedCoverUrl } from "../ipc/commands";
  import { carryPart } from "../partDrag.svelte";
  import { look } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";
  import PartMenu from "./PartMenu.svelte";

  /** The playing song in a tile that has about the shape of its cover: nothing but the cover. */
  const track = $derived(spotifyStore.playback?.track ?? null);
  const isLiked = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);

  const TOOL = "flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-white/[0.07] hover:text-ink";
</script>

<section
  data-part="info"
  class="spox-page spox-panel-enter group relative min-w-0 flex-1 overflow-hidden rounded-2xl bg-panel"
>
  {#if track}
    {#key track.albumImageUrl}
      <button
        type="button"
        disabled={!track.albumUri}
        onclick={() => track.albumUri && tabsStore.openAlbumTab({ uri: track.albumUri, name: track.albumName })}
        title={track.albumUri ? t("Albümü aç") : track.albumName}
        class="spox-swap absolute inset-0 flex items-center justify-center text-faint"
      >
        {#if track.albumImageUrl}
          <img src={cachedCoverUrl(track.albumImageUrl)} alt={track.albumName} class="h-full w-full object-cover" />
        {:else}
          <Icon name="music" size={40} />
        {/if}
      </button>
    {/key}
    <!-- The words lie on the picture, so they are white in the light theme too. -->
    <div
      class="pointer-events-none absolute inset-x-0 bottom-0 flex items-end gap-2 bg-gradient-to-t from-black/80 via-black/45 to-transparent px-3.5 pt-10 pb-3 text-[#fff]"
    >
      <div class="min-w-0 flex-1">
        <div dir="auto" class="truncate text-[14px] font-semibold tracking-tight" title={track.name}>{track.name}</div>
        <div dir="auto" class="truncate text-[12px] opacity-75">{track.artists.join(", ")}</div>
      </div>
      <button
        type="button"
        onclick={() => spotifyStore.toggleLikeTrack(track)}
        class="pointer-events-auto -me-1 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg transition-transform active:scale-90 {isLiked
          ? 'text-ok'
          : 'opacity-80 hover:opacity-100'}"
        title={isLiked ? t("Beğenilenlerden çıkar") : t("Beğen")}
        aria-label={t("Parçayı beğen")}
      >
        <Icon name={isLiked ? "heart-filled" : "heart"} size={16} />
      </button>
    </div>
  {:else}
    <div class="flex h-full items-center justify-center text-faint"><Icon name="disc" size={28} /></div>
  {/if}

  <div
    class="absolute end-2 top-2 flex items-center rounded-xl bg-raised p-0.5 opacity-0 shadow-[0_6px_18px_rgba(0,0,0,0.35)] transition-opacity group-hover:opacity-100 has-focus-visible:opacity-100 has-[[aria-expanded=true]]:opacity-100"
  >
    <div
      role="presentation"
      onpointerdown={(e) => carryPart(e, "info")}
      title={t("Taşımak için sürükle")}
      class="{TOOL} cursor-grab active:cursor-grabbing"
    >
      <Icon name="grip" size={13} />
    </div>
    <PartMenu part="info" />
    <button type="button" onclick={() => look.hide("info")} class={TOOL} aria-label={t("Kapat")} title={t("Kapat")}>
      <Icon name="close" size={13} />
    </button>
  </div>
</section>
