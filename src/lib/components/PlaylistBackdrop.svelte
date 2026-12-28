<script lang="ts">
  import { cachedCoverUrl, extractCoverTint, type CoverTint, type TrackItem } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import CoverWall from "./CoverWall.svelte";

  /** Lies behind the top of a list. The parent has to be `relative`. */
  let { coverUrl = null, tracks }: { coverUrl?: string | null; tracks: TrackItem[] } = $props();

  const WALL_COVERS = 14;

  const covers = $derived.by<string[]>(() => {
    if (appState.ecoMode) return [];
    const found = new Set<string>();
    for (const { albumImageUrl } of tracks) {
      if (albumImageUrl) found.add(albumImageUrl);
      if (found.size === WALL_COVERS) break;
    }
    return [...found];
  });
  // A handful repeated all over would look like a mistake.
  const wall = $derived(covers.length < 5 ? [] : covers);
  const main = $derived(coverUrl ?? covers[0] ?? null);
  // The calm look has no blur, and without it this would only be a large picture.
  const blurred = $derived(wall.length === 0 && !appState.calm ? cachedCoverUrl(main, 128) : null);

  let tint = $state.raw<CoverTint | null>(null);
  $effect(() => {
    const url = main;
    if (!url || appState.calm || appState.isGlass || !appState.ambientTintEnabled) {
      tint = null;
      return;
    }
    let current = true;
    void extractCoverTint(url).then((found) => {
      if (current) tint = found;
    });
    return () => (current = false);
  });
</script>

{#if tint}
  <div
    aria-hidden="true"
    class="spox-list-tint spox-view-enter"
    style="--tint: {tint.r}, {tint.g}, {tint.b};"
  ></div>
{/if}
{#if wall.length > 0}
  <CoverWall covers={wall} />
{:else if blurred}
  <div class="spox-cover-wall" aria-hidden="true">
    <img src={blurred} alt="" decoding="async" class="h-full w-full scale-125 object-cover blur-2xl" />
  </div>
{/if}
