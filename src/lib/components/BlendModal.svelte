<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { appState } from "../stores/app.svelte";
  import { blends } from "../stores/blends.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Faces from "./Faces.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();

  const link = $derived(blends.invitation ?? "");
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
      await blends.invite();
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
    <div class="spox-blend stage" class:waiting={link} class:calm={appState.calm}>
      {#if link}<span class="ring"></span><span class="ring second"></span><span class="ring third"></span>{/if}
      <span class="me">
        <Faces people={[{ name: spotifyStore.user?.displayName ?? "", imageUrl: spotifyStore.user?.avatarUrl ?? null }]} size={84} />
      </span>
      <span class="heart z-10 -mx-3 flex h-12 w-12 items-center justify-center rounded-full bg-accent text-inverse">
        <Icon name="heart-filled" size={20} />
      </span>
      <span class="friend">
        <svg viewBox="0 0 84 84" aria-hidden="true">
          <circle cx="42" cy="42" r="40.5" fill="none" stroke="currentColor" stroke-width="2.5" stroke-dasharray="7 7.14" />
        </svg>
        <Icon name="user" size={30} />
      </span>
    </div>
    {#if link}
      <p class="mt-4 text-center text-[13.5px] font-semibold text-ink" aria-live="polite">{t("Arkadaşın bekleniyor")}</p>
    {/if}
    <p class="{link ? 'mt-1 text-center' : 'mt-4'} text-[12.5px] leading-relaxed text-dim">
      {link
        ? t("O katılınca zevkinizin ne kadar uyduğunu birlikte göreceksiniz.")
        : t("Arkadaşınla zevkinizi birleştiren, her gün yenilenen ortak bir liste. Spotify hazırlar, ikinizin de kitaplığında görünür.")}
    </p>

    {#if link}
      <div class="mt-4 flex items-center gap-2 rounded-xl bg-panel py-1.5 pe-1.5 ps-3.5 ring-1 ring-white/[0.08]">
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

<style>
  .stage {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    margin-top: 16px;
    padding: 34px 0;
    border-radius: 18px;
  }
  .me,
  .friend {
    position: relative;
    z-index: 1;
    border-radius: 50%;
    animation: come 640ms cubic-bezier(0.3, 1.35, 0.5, 1) both;
  }
  .me {
    --from: -130px;
  }
  .friend {
    --from: 130px;
    display: flex;
    width: 84px;
    height: 84px;
    align-items: center;
    justify-content: center;
    color: var(--color-soft, currentColor);
  }
  .friend svg {
    position: absolute;
    inset: 0;
    animation: turn 16s linear infinite;
  }
  .waiting .friend svg {
    animation-duration: 5s;
  }
  .heart {
    animation:
      grow 420ms cubic-bezier(0.3, 1.7, 0.5, 1) 420ms both,
      beat 1300ms ease-in-out 1000ms infinite;
  }
  .ring {
    position: absolute;
    width: 90px;
    height: 90px;
    border: 2px solid rgb(var(--spox-accent-rgb, 56, 217, 232));
    border-radius: 50%;
    opacity: 0;
    animation: spread 3.6s ease-out infinite;
  }
  .second {
    animation-delay: 1.2s;
  }
  .third {
    animation-delay: 2.4s;
  }
  @keyframes come {
    from {
      opacity: 0;
      transform: translateX(var(--from));
    }
  }
  @keyframes grow {
    from {
      opacity: 0;
      transform: scale(0.3);
    }
  }
  @keyframes beat {
    0%,
    45%,
    100% {
      transform: scale(1);
    }
    20% {
      transform: scale(1.14);
    }
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes spread {
    from {
      opacity: 0.7;
      transform: scale(0.6);
    }
    to {
      opacity: 0;
      transform: scale(5);
    }
  }
  .calm :global(*) {
    animation: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .stage :global(*) {
      animation: none;
    }
  }
</style>
