<script lang="ts">
  import { t } from "../i18n";
  import { cachedCoverUrl } from "../ipc/commands";
  import { songRequestsStore } from "../stores/songRequests.svelte";
  import Icon from "./Icon.svelte";
</script>

{#if songRequestsStore.list.length > 0}
  <section class="mb-3 shrink-0 rounded-xl bg-white/[0.04] p-1.5" aria-label={t("Şarkı istekleri")}>
    <div class="flex items-center justify-between px-1.5 pt-0.5 pb-1">
      <h3 class="text-[11.5px] font-semibold text-[#d8dce3]">
        {t("Şarkı istekleri")}
        <span class="font-normal text-[#7c818d]">{songRequestsStore.list.length}</span>
      </h3>
      <button
        type="button"
        onclick={() => void songRequestsStore.refuse(null)}
        class="text-[11px] text-[#7c818d] hover:text-red-300"
      >
        {t("Hepsini reddet")}
      </button>
    </div>
    <ul class="no-scrollbar max-h-52 overflow-y-auto">
      {#each songRequestsStore.list as request (request.id)}
        {@const { track, user, source } = request}
        <li class="flex items-center gap-2.5 rounded-lg px-1.5 py-1.5">
          {#if track.albumImageUrl}
            <img
              src={cachedCoverUrl(track.albumImageUrl, 32)}
              alt=""
              loading="lazy"
              decoding="async"
              class="h-8 w-8 shrink-0 rounded-lg object-cover"
            />
          {/if}
          <div class="min-w-0 flex-1">
            <div class="truncate text-xs text-[#eceef2]">{track.name}</div>
            <div class="truncate text-[11px] text-[#7c818d]">
              {track.artists.join(", ")} · <span class={source === "kick" ? "text-emerald-300" : "text-violet-300"}>{user}</span>
            </div>
          </div>
          <button
            type="button"
            disabled={songRequestsStore.busy !== null}
            onclick={() => void songRequestsStore.accept(request)}
            class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-emerald-300 transition-colors hover:bg-emerald-500/15 disabled:opacity-50"
            title={t("Sıraya ekle")}
            aria-label={t("{0}: sıraya ekle", track.name)}
          >
            <Icon name="check" size={14} />
          </button>
          <button
            type="button"
            onclick={() => void songRequestsStore.refuse(request.id)}
            class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-[#8e939f] transition-colors hover:bg-white/[0.09] hover:text-red-300"
            title={t("Reddet")}
            aria-label={t("{0}: reddet", track.name)}
          >
            <Icon name="close" size={12} />
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}
