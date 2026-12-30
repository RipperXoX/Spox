<script lang="ts">
  import { t } from "../i18n";
  import type { BlockedItem } from "../ipc/blocked";
  import type { TrackItem } from "../ipc/commands";
  import { blockedStore } from "../stores/blocked.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    track: TrackItem;
    onDone: () => void;
  }

  let { track, onDone }: Props = $props();

  let open = $state(false);

  const choices = $derived<(BlockedItem & { label: string })[]>([
    { uri: track.uri, name: track.name, imageUrl: track.albumImageUrl, label: t("Bu şarkı") },
    ...(track.artistUris ?? [])
      .map((uri, i) => ({ uri, name: track.artists[i] ?? "", imageUrl: null }))
      .filter((artist) => artist.uri && artist.name)
      .map((artist) => ({ ...artist, label: artist.name })),
  ]);
</script>

<!-- A menu entry: what of this song is not to be played any more. -->
{#if track.uri.startsWith("spotify:track:")}
  <button
    type="button"
    aria-expanded={open}
    onclick={() => (open = !open)}
    class="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-start text-soft transition-colors hover:bg-white/[0.07]"
  >
    <span class="flex items-center gap-2.5">
      <Icon name="block" size={13} />
      <span>{blockedStore.hides(track) ? t("Engeli Düzenle") : t("Bir Daha Çalma")}</span>
    </span>
    <Icon name="chevron-down" size={12} class={open ? "rotate-180" : ""} />
  </button>
  {#if open}
    <div class="my-1 space-y-0.5 rounded-xl bg-black/20 p-1">
      {#each choices as { label, ...item } (item.uri)}
        {@const blocked = blockedStore.has(item.uri)}
        <button
          type="button"
          aria-pressed={blocked}
          onclick={() => {
            void blockedStore.toggle(item);
            onDone();
          }}
          class="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-start text-[11.5px] text-dim hover:bg-white/[0.08] hover:text-white"
        >
          <span dir="auto" class="min-w-0 truncate">{label}</span>
          {#if blocked}<span class="shrink-0 text-red-300/90">{t("Engelli")}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
{/if}
