<script lang="ts">
  import { locale, t } from "../i18n";
  import { alarmStore } from "../stores/alarm.svelte";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { sleepTimer } from "../stores/sleepTimer.svelte";

  let { onClose }: { onClose: () => void } = $props();
</script>

<div
  class="fixed inset-0 z-40"
  role="presentation"
  onclick={onClose}
>
  <div
    class="spox-pop-enter fixed {look.playerMenuAt(appState.playerPosition === 'bottom' ? 'end-24 bottom-22' : 'end-24 top-28')} w-52 rounded-2xl bg-raised p-2 shadow-[0_16px_44px_rgba(0,0,0,0.55)] ring-1 ring-white/[0.08]"
    role="menu"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.key === "Escape" && onClose()}
  >
    <div class="px-2.5 py-1.5 text-[11px] font-medium text-muted">
      {t("Uyku Zamanlayıcısı")}
    </div>
    {#each [5, 15, 30, 45, 60] as mins (mins)}
      <button
        type="button"
        onclick={() => {
          void sleepTimer.set(mins);
          onClose();
        }}
        class="flex w-full items-center justify-between rounded-xl px-2.5 py-1.5 text-start text-xs text-soft transition-colors hover:bg-white/[0.07] hover:text-white"
      >
        <span>{t("{0} dakika", mins)}</span>
      </button>
    {/each}
    <button
      type="button"
      onclick={() => {
        void sleepTimer.setAfterSong();
        onClose();
      }}
      class="flex w-full items-center rounded-xl px-2.5 py-1.5 text-start text-xs text-soft transition-colors hover:bg-white/[0.07] hover:text-white"
    >
      {t("Bu şarkı bitince")}
    </button>
    <div class="my-1 h-px bg-white/[0.06]"></div>
    <button
      type="button"
      onclick={() => {
        appState.alarmModal = true;
        onClose();
      }}
      class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-1.5 text-start text-xs text-soft transition-colors hover:bg-white/[0.07] hover:text-white"
    >
      <span>{t("Müzikle Uyan")}</span>
      {#if alarmStore.view.nextAt}
        <span class="text-[11px] text-accent-soft tabular-nums">
          {new Date(alarmStore.view.nextAt).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}
        </span>
      {/if}
    </button>
    {#if sleepTimer.endsAt || sleepTimer.afterSong}
      <div class="my-1 h-px bg-white/[0.06]"></div>
      <button
        type="button"
        onclick={() => {
          void sleepTimer.set(null);
          onClose();
        }}
        class="flex w-full items-center rounded-xl px-2.5 py-1.5 text-start text-xs text-red-300 transition-colors hover:bg-red-500/15"
      >
        {t("Zamanlayıcıyı Kapat")}
      </button>
    {/if}
  </div>
</div>
