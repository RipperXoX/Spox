<script lang="ts" generics="K extends ViewKind">
  import { look, VIEWS, type ViewKind } from "../stores/look.svelte";
  import LookSketch from "./LookSketch.svelte";

  /** The looks of one part as small drawings. */
  let { kind, wide = false }: { kind: K; wide?: boolean } = $props();
</script>

<div
  class="grid gap-2 {wide ? 'grid-cols-[repeat(auto-fill,minmax(96px,1fr))]' : 'grid-cols-3'}"
  role="group"
>
  {#each VIEWS[kind] as option (option.value)}
    {@const on = look.views[kind] === option.value}
    <button
      type="button"
      aria-pressed={on}
      onclick={() => look.setView(kind, option.value as (typeof look.views)[K])}
      class="group min-w-0 text-start"
    >
      <span
        class="flex aspect-[8/5] w-full items-center justify-center overflow-hidden rounded-xl bg-white/[0.05] ring-inset transition-[background-color,box-shadow] group-hover:bg-white/[0.09] {on
          ? 'text-[var(--spox-accent)] ring-2 ring-accent'
          : 'text-mid ring-1 ring-white/[0.08]'}"
      >
        <LookSketch name="{kind}-{option.value}" />
      </span>
      <span dir="auto" class="mt-1 block truncate text-[11.5px] {on ? 'font-medium text-ink' : 'text-mid'}">
        {option.label}
      </span>
    </button>
  {/each}
</div>
