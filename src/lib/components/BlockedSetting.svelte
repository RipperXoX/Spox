<script lang="ts">
  import { t } from "../i18n";
  import { BUTTON } from "../buttonStyles";
  import { cachedCoverUrl } from "../ipc/commands";
  import { blockedStore } from "../stores/blocked.svelte";
  import Icon from "./Icon.svelte";
  import SettingRow from "./SettingRow.svelte";

  let open = $state(false);
  const items = $derived(blockedStore.items);
</script>

<SettingRow
  title={t("Engellenenler")}
  badge={items.length > 0 ? String(items.length) : null}
  hint={items.length > 0
    ? t("Listelerde ve radyolarda kendiliğinden çalmazlar. Kendin seçersen yine çalar.")
    : t("Bir şarkıya ya da sanatçıya sağ tıklayıp \"Bir Daha Çalma\" dersen burada görünür.")}
>
  {#if items.length > 0}
    <button type="button" aria-expanded={open} class={BUTTON} onclick={() => (open = !open)}>
      {open ? t("Gizle") : t("Göster")}
    </button>
  {/if}
  {#snippet more()}
    {#if open && items.length > 0}
      <ul class="spox-view-enter mt-2.5 max-h-72 overflow-y-auto rounded-xl bg-white/[0.04] p-1">
        {#each items as item (item.uri)}
          {@const isArtist = item.uri.startsWith("spotify:artist:")}
          <li class="flex items-center gap-3 rounded-lg px-2.5 py-1.5 text-[12px] hover:bg-white/[0.04]">
            {#if item.imageUrl}
              <img
                src={cachedCoverUrl(item.imageUrl, 32)}
                alt=""
                loading="lazy"
                class="h-8 w-8 shrink-0 object-cover {isArtist ? 'rounded-full' : 'rounded-lg'}"
              />
            {:else}
              <span
                class="flex h-8 w-8 shrink-0 items-center justify-center bg-white/[0.05] text-faint {isArtist
                  ? 'rounded-full'
                  : 'rounded-lg'}"
              >
                <Icon name={isArtist ? "user" : "music"} size={13} />
              </span>
            {/if}
            <span dir="auto" class="min-w-0 flex-1 truncate text-soft">{item.name || t("Adı alınamadı")}</span>
            <span class="shrink-0 text-muted">{isArtist ? t("Sanatçı") : t("Şarkı")}</span>
            <button type="button" class={BUTTON} onclick={() => void blockedStore.toggle(item)}>
              {t("Engeli kaldır")}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/snippet}
</SettingRow>
