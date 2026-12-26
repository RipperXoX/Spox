<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    hint?: string;
    /** A short state next to the title. */
    badge?: string | null;
    error?: string | null;
    /** The control at the right end. */
    children?: Snippet;
    /** What opens below the row. */
    more?: Snippet;
  }

  let { title, hint, badge = null, error = null, children, more }: Props = $props();
</script>

<div class="py-3.5">
  <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2.5">
    <div class="min-w-0 flex-1 basis-56">
      <div class="flex items-center gap-2">
        <span class="text-[13px] font-medium text-[#eceef2]">{title}</span>
        {#if badge}
          <span class="rounded-full bg-white/[0.08] px-2 py-0.5 text-[10.5px] font-medium text-[#b7bcc6]">
            {badge}
          </span>
        {/if}
      </div>
      {#if hint}
        <div class="mt-0.5 text-[11.5px] leading-snug text-[#787d89]">{hint}</div>
      {/if}
      {#if error}
        <div class="mt-1 text-[11px] text-amber-300">{error}</div>
      {/if}
    </div>
    {#if children}
      <div class="flex shrink-0 items-center gap-1.5">{@render children()}</div>
    {/if}
  </div>
  {@render more?.()}
</div>
