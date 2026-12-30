<script lang="ts">
  import { spotifyStore } from "../stores/spotify.svelte";
</script>

{#if spotifyStore.toastMessage}
  <div
    class="spox-toast-enter fixed bottom-22 left-1/2 z-50 flex max-w-[min(560px,90vw)] -translate-x-1/2 items-center gap-3 rounded-xl bg-raised px-4 py-2 text-xs text-ink shadow-[0_12px_32px_rgba(0,0,0,0.45)] ring-1 ring-white/[0.08] {spotifyStore.toastAction
      ? ''
      : 'pointer-events-none'}"
    role="status"
  >
    <span dir="auto" class="min-w-0 truncate">{spotifyStore.toastMessage}</span>
    {#if spotifyStore.toastAction}
      {@const action = spotifyStore.toastAction}
      <button
        type="button"
        onclick={() => {
          // Hiding it clears `action` as well.
          const { run } = action;
          spotifyStore.hideToast();
          run();
        }}
        class="shrink-0 rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-accent-soft transition-colors hover:bg-white/[0.1]"
      >
        {action.label}
      </button>
    {/if}
  </div>
{/if}
