<script lang="ts">
  import { t } from "../i18n";
  import { readReleaseNotes } from "../releaseNotes";
  import { appState } from "../stores/app.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    /** The running version, once it is known. */
    version: string | null;
  }

  let { version }: Props = $props();

  const LAST_VERSION_KEY = "spox:last-version";
  // Read before anything writes settings. Someone who has none starts Spox for the first time.
  const usedBefore = localStorage.getItem("spox:ui-settings:v1") !== null;
  const { headline, news, fixes } = readReleaseNotes();

  let closeEl = $state<HTMLButtonElement | null>(null);

  // Opens by itself once after an update.
  $effect(() => {
    if (!version) return;
    const last = localStorage.getItem(LAST_VERSION_KEY);
    if (last === version) return;
    try {
      localStorage.setItem(LAST_VERSION_KEY, version);
    } catch {
      // It would open at every start.
      return;
    }
    if (last !== null || usedBefore) appState.releaseNotesOpen = true;
  });

  function close() {
    appState.releaseNotesOpen = false;
  }

  $effect(() => {
    if (!appState.releaseNotesOpen) return;
    closeEl?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
</script>

{#if appState.releaseNotesOpen}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-6 backdrop-blur-sm"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) close();
    }}
  >
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="release-notes-title"
      class="spox-pop-enter relative flex max-h-[min(100%,540px)] w-full max-w-xl flex-col overflow-hidden rounded-3xl bg-[#181a1f] shadow-[0_28px_80px_rgba(0,0,0,0.7)] ring-1 ring-white/[0.09]"
    >
      <div
        class="pointer-events-none absolute -top-40 left-1/2 h-72 w-[560px] -translate-x-1/2 rounded-full blur-3xl"
        style="background: radial-gradient(circle, rgba(var(--spox-accent-rgb, 56, 217, 232), 0.2), transparent 70%);"
      ></div>

      <div class="relative flex items-start justify-between gap-4 px-6 pt-5 pb-4">
        <div>
          <span
            class="inline-flex rounded-full bg-[#38d9e8]/12 px-2.5 py-0.5 text-[11px] font-semibold text-[#5eead4] ring-1 ring-[#38d9e8]/30"
          >
            Spox {version ? `v${version}` : ""}
          </span>
          <h2 id="release-notes-title" class="mt-2 text-[19px] leading-tight font-bold tracking-tight text-balance text-[#eceef2]">
            {headline || t("Sürüm notları")}
          </h2>
        </div>
        <button
          type="button"
          onclick={close}
          class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl text-[#8e939f] hover:bg-white/[0.08] hover:text-white"
          aria-label={t("Kapat")}
        >
          <Icon name="close" size={14} />
        </button>
      </div>

      <div class="relative min-h-0 flex-1 overflow-y-auto px-6 pb-5">
        {#if news.length > 0}
          <h3 class="text-[15px] font-bold tracking-tight text-[#5eead4]">{t("Yenilikler")}</h3>
          <ul class="mt-2.5 grid gap-2 sm:grid-cols-2">
            {#each news as item, i (i)}
              <!-- The first one is the main news. The last one fills its row when it would stand alone. -->
              <li
                class="rounded-xl px-4 py-3 {i === 0
                  ? 'bg-[#38d9e8]/12 ring-1 ring-[#38d9e8]/30 sm:col-span-2'
                  : 'bg-white/[0.05]'} {i > 0 && i === news.length - 1 && i % 2 === 1 ? 'sm:col-span-2' : ''}"
              >
                {#if item.title}
                  <div class="font-semibold text-[#eceef2] {i === 0 ? 'text-[14.5px]' : 'text-[13.5px]'}">{item.title}</div>
                {/if}
                <p class="mt-0.5 text-[12.5px] leading-normal text-[#b7bcc6]">{item.text}</p>
              </li>
            {/each}
          </ul>
        {/if}

        {#if fixes.length > 0}
          <h3 class="text-[14px] font-semibold text-[#d5d8e0] {news.length > 0 ? 'mt-5 border-t border-white/[0.06] pt-4' : ''}">
            {t("Düzeltmeler")}
          </h3>
          <ul class="mt-2.5 space-y-2">
            {#each fixes as item, i (i)}
              <li class="flex gap-2.5 text-[12.5px] leading-normal text-[#989da8]">
                <Icon name="check" size={13} class="mt-[3px] shrink-0 text-[#8b909c]" />
                <span>
                  {#if item.title}<span class="font-medium text-[#d5d8e0]">{item.title}:</span>{/if}
                  {item.text}
                </span>
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <div class="relative flex justify-end border-t border-white/[0.06] px-6 py-3">
        <button
          bind:this={closeEl}
          type="button"
          onclick={close}
          class="rounded-xl bg-[#38d9e8] px-5 py-2 text-[12.5px] font-semibold text-[#111214] transition-all hover:brightness-110"
        >
          {t("Tamam")}
        </button>
      </div>
    </div>
  </div>
{/if}
