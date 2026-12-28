<script lang="ts">
  import { t } from "../i18n";
  import type { TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  let { track, onDone }: { track: TrackItem; onDone: () => void } = $props();

  const TIMES = [2, 3, 4, 5, 10];
  let open = $state(false);
  const playing = $derived(spotifyStore.playback?.track?.uri === track.uri);
</script>

<button
  type="button"
  aria-expanded={open}
  onclick={() => (open = !open)}
  class="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] transition-colors hover:bg-white/[0.07]"
>
  <span class="flex items-center gap-2.5">
    <Icon name="repeat" size={13} />
    <span>{playing ? t("Birkaç Kez Çal") : t("Sıraya Birkaç Kez Ekle")}</span>
  </span>
  <Icon name="chevron-down" size={12} class={open ? "rotate-180" : ""} />
</button>
{#if open}
  <div class="my-1 flex gap-1 rounded-xl bg-white/[0.05] p-1">
    {#each TIMES as times (times)}
      <button
        type="button"
        onclick={() => {
          void spotifyStore.playTimes(track, times);
          onDone();
        }}
        aria-label={t("{0} kez", times)}
        class="flex-1 rounded-lg py-1.5 text-center text-[11.5px] font-medium text-[#b7bcc6] tabular-nums transition-colors hover:bg-white/[0.08] hover:text-white"
      >
        {times}×
      </button>
    {/each}
  </div>
{/if}
