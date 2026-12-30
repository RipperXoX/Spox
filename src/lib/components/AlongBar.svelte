<script lang="ts">
  import { t } from "../i18n";
  import { cachedCoverUrl } from "../ipc/commands";
  import { alongStore } from "../stores/along.svelte";
  import Icon from "./Icon.svelte";

  const along = $derived(alongStore.current);
</script>

{#if along}
  <section
    aria-label={t("Eşlik et")}
    class="mx-2 mb-2 flex h-10 shrink-0 items-center gap-2.5 rounded-xl bg-accent/10 pe-1.5 ps-3 text-[12.5px]"
  >
    <span class="flex h-6 w-6 shrink-0 items-center justify-center overflow-hidden rounded-full bg-track text-mid">
      {#if along.userImageUrl}
        <img src={cachedCoverUrl(along.userImageUrl, 24)} alt="" class="h-full w-full object-cover" />
      {:else}
        <Icon name="user" size={12} />
      {/if}
    </span>
    <span dir="auto" class="min-w-0 truncate font-medium text-ink">{t("{0} ile dinliyorsun", along.userName)}</span>
    {#if along.waiting}
      <span dir="auto" class="min-w-0 truncate text-dim">{t("Sıradaki şarkısı bekleniyor")}</span>
    {/if}
    <span class="flex-1"></span>
    <button
      type="button"
      onclick={() => void alongStore.stop()}
      class="h-7 shrink-0 rounded-lg px-2.5 text-xs font-medium text-soft transition-colors hover:bg-white/[0.1] hover:text-white"
    >
      {t("Bırak")}
    </button>
  </section>
{/if}
