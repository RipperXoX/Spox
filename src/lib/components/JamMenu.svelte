<script lang="ts">
  import { t } from "../i18n";
  import { portal } from "../portal";
  import { appState } from "../stores/app.svelte";
  import { jamStore } from "../stores/jam.svelte";
  import Icon from "./Icon.svelte";

  const WIDTH = 208;
  let button = $state<HTMLButtonElement | null>(null);
  /** Where the button was when the menu opened. The panel cuts off what hangs over its edge, so the
      menu stands in the window instead. */
  let at = $state<DOMRect | null>(null);
  const left = $derived(at ? Math.max(8, Math.min(at.right - WIDTH, innerWidth - WIDTH - 8)) : 0);

  const ITEM =
    "flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-start text-[12.5px] text-ink transition-colors hover:bg-white/[0.08]";

  function choose(action: () => void) {
    at = null;
    action();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && (at = null)} onresize={() => (at = null)} />

<!-- The way into a Jam. An open one has a tab of its own. -->
{#if !jamStore.current}
  <button
    bind:this={button}
    type="button"
    disabled={jamStore.busy}
    aria-haspopup="menu"
    aria-label="Jam"
    aria-expanded={at !== null}
    onclick={() => (at = at ? null : button!.getBoundingClientRect())}
    class="flex h-7 items-center gap-1.5 rounded-lg px-2 text-[11.5px] font-medium transition-colors hover:bg-white/[0.08] hover:text-white disabled:opacity-60 {at
      ? 'bg-white/[0.08] text-white'
      : 'text-dim'}"
    title={t("Jam'de herkes aynı sıraya şarkı ekler.")}
  >
    <Icon name="users" size={13} />
    <span class="@max-[300px]/part:hidden">{jamStore.busy ? t("Başlatılıyor...") : "Jam"}</span>
  </button>
  {#if at}
    <div use:portal>
      <div class="fixed inset-0 z-[70]" role="presentation" onclick={() => (at = null)}></div>
      <div
        role="menu"
        aria-label="Jam"
        style="left: {left}px; top: {at.bottom + 4}px; width: {WIDTH}px;"
        class="spox-pop-enter fixed z-[71] rounded-xl bg-raised p-1 shadow-[0_12px_32px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.1]"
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
    </div>
  {/if}
{/if}
