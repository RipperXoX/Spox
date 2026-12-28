<script lang="ts">
  import { keyCaps } from "../shortcuts";

  let { combo }: { combo: string } = $props();
</script>

<span class="inline-flex items-center gap-1">
  {#each keyCaps(combo) as key, i (i)}
    <kbd
      class="inline-flex h-6 min-w-6 items-center justify-center rounded-md bg-white/[0.08] px-1.5 font-sans text-[11.5px] font-medium text-[#d8dce3] ring-1 ring-white/[0.12]"
    >
      {key}
    </kbd>
  {/each}
</span>
