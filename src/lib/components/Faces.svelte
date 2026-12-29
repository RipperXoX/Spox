<script lang="ts">
  import { cachedCoverUrl } from "../ipc/commands";
  import Icon from "./Icon.svelte";

  interface Props {
    people: { name: string; imageUrl: string | null }[];
    /** The width of a picture in pixels. */
    size: number;
    most?: number;
  }

  let { people, size, most = 4 }: Props = $props();

  const more = $derived(people.length - most);
</script>

<!-- The pictures of a few people, one over the other. -->
<div class="flex shrink-0">
  {#each people.slice(0, most) as person, i (i)}
    <span
      class="flex items-center justify-center overflow-hidden rounded-full bg-track text-mid ring-1 ring-black/20"
      style={`width: ${size}px; height: ${size}px; margin-left: ${i ? -size / 4 : 0}px`}
      title={person.name}
    >
      {#if person.imageUrl}
        <img src={cachedCoverUrl(person.imageUrl, size)} alt="" class="h-full w-full object-cover" />
      {:else}
        <Icon name="user" size={size * 0.375} />
      {/if}
    </span>
  {:else}
    <span
      class="flex items-center justify-center rounded-full bg-track text-mid"
      style={`width: ${size}px; height: ${size}px`}
    >
      <Icon name="users" size={size * 0.375} />
    </span>
  {/each}
  {#if more > 0}
    <span
      class="flex items-center justify-center rounded-full bg-track text-[11px] font-semibold text-soft ring-1 ring-black/20"
      style={`width: ${size}px; height: ${size}px; margin-left: ${-size / 4}px`}
    >
      +{more}
    </span>
  {/if}
</div>
