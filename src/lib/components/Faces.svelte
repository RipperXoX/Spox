<script lang="ts">
  import { locale } from "../i18n";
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

  /** Without a picture everybody has a colour of their own. */
  function colourOf(name: string): string {
    let sum = 0;
    for (const letter of name) sum = (sum * 31 + letter.codePointAt(0)!) % 360;
    return `linear-gradient(145deg, hsl(${sum} 52% 48%), hsl(${(sum + 38) % 360} 56% 34%))`;
  }
</script>

<!-- The pictures of a few people, one over the other. -->
<div class="flex shrink-0">
  {#each people.slice(0, most) as person, i (i)}
    <span
      class="flex items-center justify-center overflow-hidden rounded-full bg-track text-mid ring-1 ring-black/20"
      style={`width: ${size}px; height: ${size}px; margin-inline-start: ${i ? -size / 4 : 0}px`}
      title={person.name}
    >
      {#if person.imageUrl}
        <img src={cachedCoverUrl(person.imageUrl, size)} alt="" class="h-full w-full object-cover" />
      {:else if person.name.trim()}
        <span
          class="flex h-full w-full items-center justify-center font-semibold"
          style={`background: ${colourOf(person.name)}; color: #fff; font-size: ${Math.round(size * 0.42)}px`}
        >
          {[...person.name.trim()][0].toLocaleUpperCase(locale)}
        </span>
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
      style={`width: ${size}px; height: ${size}px; margin-inline-start: ${-size / 4}px`}
    >
      +{more}
    </span>
  {/if}
</div>
