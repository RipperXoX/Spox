<script lang="ts">
  import { cachedCoverUrl } from "../ipc/commands";
  import Icon from "./Icon.svelte";

  interface Props {
    imageUrl?: string | null;
    mosaicUrls?: string[];
    alt: string;
    sizeClass?: string;
    roundedClass?: string;
    iconSize?: number;
  }

  let {
    imageUrl = null,
    mosaicUrls = [],
    alt,
    sizeClass = "h-10 w-10",
    roundedClass = "rounded-lg",
    iconSize = 14,
  }: Props = $props();

  let singleFailed = $state(false);

  // Fixed boxes name their size ("h-10"); the others are cards of up to 200 px.
  const boxPx = $derived(Number(sizeClass.match(/\bh-(\d+)\b/)?.[1] ?? 50) * 4);

  $effect(() => {
    const _u = imageUrl;
    void _u;
    singleFailed = false;
  });

  const resolvedMosaic = $derived(
    mosaicUrls
      .slice(0, 4)
      .map((u) => cachedCoverUrl(u, boxPx / 2))
      .filter((u): u is string => Boolean(u))
  );
  const resolvedSingle = $derived(
    !singleFailed
      ? (cachedCoverUrl(imageUrl, boxPx) ?? (resolvedMosaic.length === 1 ? resolvedMosaic[0] : null))
      : resolvedMosaic.length === 1
        ? resolvedMosaic[0]
        : null
  );
</script>

{#if resolvedSingle}
  <img
    src={resolvedSingle}
    {alt}
    loading="lazy"
    decoding="async"
    onerror={() => (singleFailed = true)}
    class="{sizeClass} {roundedClass} shrink-0 bg-white/[0.04] object-cover"
  />
{:else if resolvedMosaic.length >= 2}
  <div class="{sizeClass} {roundedClass} grid shrink-0 grid-cols-2 grid-rows-2 overflow-hidden bg-white/[0.04]">
    {#each [0, 1, 2, 3] as idx (idx)}
      {@const src = resolvedMosaic[idx % resolvedMosaic.length]}
      <img
        {src}
        alt=""
        loading="lazy"
        decoding="async"
        class="h-full w-full object-cover"
      />
    {/each}
  </div>
{:else}
  <div
    class="{sizeClass} {roundedClass} flex shrink-0 items-center justify-center bg-white/[0.05] text-[#6d727e]"
  >
    <Icon name="music" size={iconSize} />
  </div>
{/if}
