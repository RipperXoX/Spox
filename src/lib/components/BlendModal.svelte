<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { createBlend } from "../ipc/blend";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();

  let link = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  onMount(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Not done when the window opens: every invitation shows up in the library on Spotify.
  async function create() {
    busy = true;
    error = null;
    try {
      link = await createBlend();
      copy();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  function copy() {
    void spotifyStore.copyShareLink(link, t("Blend daveti"));
  }

  function openInvitation() {
    onClose();
    appState.linkModal = { link: "" };
  }
</script>

<div
  class="fixed inset-0 z-40 flex items-start justify-center bg-black/55 px-4 pt-28 backdrop-blur-[2px]"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby="blend-title"
    class="spox-pop-enter w-full max-w-md rounded-2xl bg-raised p-5 shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
  >
    <div class="flex items-center justify-between">
      <h2 id="blend-title" class="text-base font-medium text-ink">{t("Blend Oluştur")}</h2>
      <button
        type="button"
        onclick={onClose}
        class="flex h-7 w-7 items-center justify-center rounded-lg text-mid hover:bg-white/[0.08] hover:text-white"
        aria-label={t("Kapat")}
      >
        <Icon name="close" size={13} />
      </button>
    </div>
    <p class="mt-1.5 text-xs leading-relaxed text-dim">
      {t("Arkadaşınla zevkinizi birleştiren, her gün yenilenen ortak bir liste. Spotify hazırlar, ikinizin de kitaplığında görünür.")}
    </p>

    {#if link}
      <div class="mt-4 flex items-center gap-2 rounded-xl bg-panel py-1.5 pr-1.5 pl-3.5 ring-1 ring-white/[0.08]">
        <input
          readonly
          value={link}
          aria-label={t("Blend davet bağlantısı")}
          onfocus={(e) => e.currentTarget.select()}
          class="min-w-0 flex-1 bg-transparent text-[13px] text-ink outline-none"
        />
        <button type="button" class="{PRIMARY} shrink-0" onclick={copy}>{t("Kopyala")}</button>
      </div>
      <p class="mt-2.5 text-[11.5px] leading-relaxed text-mid">
        {t("Bağlantıyı arkadaşına gönder. O katılınca liste hazırlanır, Spox'u ya da Spotify'ı kullanması yeterli.")}
      </p>
    {:else}
      <button type="button" disabled={busy} class="{PRIMARY} mt-4 !py-2" onclick={() => void create()}>
        {busy ? t("Hazırlanıyor...") : t("Davet bağlantısı oluştur")}
      </button>
    {/if}
    {#if error}
      <div role="alert" class="mt-3 rounded-xl bg-red-500/10 px-3 py-2 text-xs text-red-300 ring-1 ring-red-400/20">
        {error}
      </div>
    {/if}

    <div class="mt-5 flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.06] pt-4">
      <span class="text-xs text-dim">{t("Seni mi davet ettiler?")}</span>
      <button type="button" class={BUTTON} onclick={openInvitation}>{t("Daveti yapıştır")}</button>
    </div>
  </div>
</div>
