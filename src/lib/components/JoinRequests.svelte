<script lang="ts">
  import { slide } from "svelte/transition";
  import { t } from "../i18n";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { appState } from "../stores/app.svelte";
  import { discordStore } from "../stores/discord.svelte";
  import Faces from "./Faces.svelte";

  interface Props {
    /** Over the page, for when the pane of the Jam is not open. */
    floating?: boolean;
  }

  let { floating = false }: Props = $props();

  const motionMs = $derived(
    appState.calm || matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 200
  );
</script>

<!-- Those who ask on Discord to join the Jam. They wait until the user answers. -->
<div
  class={floating ? "pointer-events-none fixed top-14 end-4 z-40 w-72" : "shrink-0"}
  aria-live="polite"
>
  {#each discordStore.requests.slice(0, 3) as request (request.id)}
    <div transition:slide={{ duration: motionMs }} class="pointer-events-auto pb-2">
      <div
        class="rounded-2xl p-3.5 {floating
          ? 'bg-raised shadow-[0_12px_32px_rgba(0,0,0,0.45)] ring-1 ring-white/[0.08]'
          : 'bg-white/[0.06]'}"
      >
        <div class="flex items-center gap-3">
          <Faces people={[request]} size={36} />
          <div class="min-w-0 flex-1">
            <div dir="auto" class="truncate text-[13px] font-semibold text-ink">{request.name}</div>
            <div class="text-[11.5px] text-dim">{t("Discord'dan Jam'ine katılmak istiyor")}</div>
          </div>
        </div>
        <div class="mt-3 flex gap-2">
          <button type="button" class="{PRIMARY} flex-1" onclick={() => discordStore.answer(request, true)}>
            {t("Kabul Et")}
          </button>
          <button type="button" class="{BUTTON} flex-1" onclick={() => discordStore.answer(request, false)}>
            {t("Reddet")}
          </button>
        </div>
      </div>
    </div>
  {/each}
</div>
