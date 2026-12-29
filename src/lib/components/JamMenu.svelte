<script lang="ts">
  import { t } from "../i18n";
  import { appState } from "../stores/app.svelte";
  import { jamStore } from "../stores/jam.svelte";
  import Icon from "./Icon.svelte";

  let open = $state(false);
  let root = $state<HTMLElement | null>(null);

  const ITEM =
    "flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-[12.5px] text-ink transition-colors hover:bg-white/[0.08]";

  function choose(action: () => void) {
    open = false;
    action();
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (open && !root?.contains(e.target as Node)) open = false;
  }}
  onkeydown={(e) => {
    if (e.key === "Escape") open = false;
  }}
/>

<!-- The way into a Jam. An open one has a tab of its own. -->
{#if !jamStore.current}
  <div bind:this={root} class="relative">
    <button
      type="button"
      disabled={jamStore.busy}
      aria-haspopup="menu"
      aria-expanded={open}
      onclick={() => (open = !open)}
      class="flex h-7 items-center gap-1.5 rounded-lg px-2 text-[11.5px] font-medium transition-colors hover:bg-white/[0.08] hover:text-white disabled:opacity-60 {open
        ? 'bg-white/[0.08] text-white'
        : 'text-dim'}"
      title={t("Jam'de herkes aynı sıraya şarkı ekler.")}
    >
      <Icon name="users" size={13} />
      {jamStore.busy ? t("Başlatılıyor...") : "Jam"}
    </button>
    {#if open}
      <div
        role="menu"
        aria-label="Jam"
        class="absolute top-full right-0 z-30 mt-1 w-52 rounded-xl bg-raised p-1 shadow-[0_12px_32px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.1]"
      >
        <button type="button" role="menuitem" class={ITEM} onclick={() => choose(() => void jamStore.start())}>
          <Icon name="plus" size={14} class="shrink-0 text-dim" />
          {t("Jam Başlat")}
        </button>
        <button
          type="button"
          role="menuitem"
          class={ITEM}
          onclick={() => choose(() => (appState.linkModal = { link: "" }))}
        >
          <Icon name="link" size={14} class="shrink-0 text-dim" />
          {t("Bağlantıyla Katıl")}
        </button>
      </div>
    {/if}
  </div>
{/if}
