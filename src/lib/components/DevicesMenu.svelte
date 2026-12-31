<script lang="ts">
  import { t } from "../i18n";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  let { onClose }: { onClose: () => void } = $props();
</script>

<div
  class="fixed inset-0 z-40"
  role="presentation"
  onclick={onClose}
>
  <div
    class="spox-pop-enter fixed {look.playerMenuAt(appState.playerPosition === 'bottom' ? 'end-4 bottom-22' : 'end-4 top-28')} w-64 rounded-2xl bg-raised p-2 shadow-[0_16px_44px_rgba(0,0,0,0.55)] ring-1 ring-white/[0.08]"
    role="menu"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.key === "Escape" && onClose()}
  >
    <div class="flex items-center justify-between px-2.5 py-1.5">
      <span class="text-[11px] font-medium text-muted">{t("Çalma Cihazı")}</span>
      <button
        type="button"
        onclick={() => void spotifyStore.refreshDevices()}
        class="text-[10.5px] text-mid transition-colors hover:text-white"
      >
        {t("Yenile")}
      </button>
    </div>

    <button
      type="button"
      onclick={() => {
        void spotifyStore.activateLocalAudio();
        onClose();
      }}
      class="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-start text-[12.5px] text-ink transition-colors hover:bg-white/[0.07]"
    >
      <div class="flex items-center gap-2.5">
        <Icon name="device" size={14} class="text-ok" />
        <div>
          <div>Spox</div>
          <div class="text-[10.5px] text-muted">
            {spotifyStore.localEngine?.running ? t("Bu bilgisayar • Yerel motor") : t("Yerel motoru başlat")}
          </div>
        </div>
      </div>
      {#if spotifyStore.playback?.device?.id === "local-spox" || (!spotifyStore.playback?.device && spotifyStore.localEngine?.running)}
        <Icon name="check" size={14} class="text-ok" />
      {/if}
    </button>

    {#if spotifyStore.devices.length > 0}
      <div class="my-1.5 h-px bg-white/[0.06]"></div>
      {#each spotifyStore.devices as dev (dev.id ?? dev.name)}
        <button
          type="button"
          onclick={() => {
            if (dev.id) void spotifyStore.selectDevice(dev.id);
            onClose();
          }}
          class="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-start text-[12.5px] transition-colors hover:bg-white/[0.07] {dev.isActive
            ? 'text-ink'
            : 'text-mid'}"
        >
          <div class="min-w-0">
            <div dir="auto" class="truncate">{dev.name}</div>
            <div class="text-[10.5px] text-faint">{dev.deviceType}</div>
          </div>
          {#if dev.isActive}
            <Icon name="check" size={14} class="shrink-0 text-ok" />
          {/if}
        </button>
      {/each}
    {/if}
  </div>
</div>
