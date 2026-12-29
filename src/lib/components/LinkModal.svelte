<script lang="ts">
  import { t } from "../i18n";
  import { tick, untrack } from "svelte";
  import { resolveSpotifyLink, type LinkTarget } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { hasSpotifyLink } from "../spotifyLink";
  import { appState } from "../stores/app.svelte";
  import Icon from "./Icon.svelte";
  import BlendInvite from "./BlendInvite.svelte";
  import JamInvite from "./JamInvite.svelte";
  import LinkCard from "./LinkCard.svelte";

  let text = $state("");
  let target = $state<LinkTarget | null>(null);
  let errorText = $state<string | null>(null);
  let busy = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  let seq = 0;

  function close() {
    appState.linkModal = null;
  }

  async function resolve() {
    const run = ++seq;
    const link = text.trim();
    target = null;
    errorText = null;
    busy = false;
    if (!link) return;
    if (!hasSpotifyLink(link)) {
      errorText = t("Bu bir Spotify bağlantısına benzemiyor.");
      return;
    }
    busy = true;
    try {
      const found = await resolveSpotifyLink(link);
      if (run === seq) target = found;
    } catch (err) {
      if (run === seq) errorText = errorMessage(err);
    } finally {
      if (run === seq) busy = false;
    }
  }

  // Opens with the pasted link, or empty from a button. Pasting again replaces it.
  $effect(() => {
    const request = appState.linkModal;
    if (!request) return;
    text = request.link;
    // Reads the text. Without this each typed letter would put the first link back.
    untrack(() => void resolve());
    void tick().then(() => inputEl?.focus());
  });

  $effect(() => {
    if (!appState.linkModal) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
</script>

{#if appState.linkModal}
  <div
    class="fixed inset-0 z-40 flex items-start justify-center bg-black/55 px-4 pt-28 backdrop-blur-[2px]"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) close();
    }}
  >
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="link-modal-title"
      class="spox-pop-enter w-full max-w-lg rounded-2xl bg-raised p-5 shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
    >
      <div class="flex items-center justify-between">
        <h2 id="link-modal-title" class="text-base font-medium text-ink">{t("Bağlantıyla Ekle")}</h2>
        <button
          type="button"
          onclick={close}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-mid hover:bg-white/[0.08] hover:text-white"
          aria-label={t("Kapat")}
        >
          <Icon name="close" size={13} />
        </button>
      </div>
      <p class="mt-1 text-xs text-mid">
        {t("Çalma listesi, şarkı, albüm, sanatçı, podcast, profil, Blend veya Jam daveti bağlantısını yapıştır.")}
      </p>

      <div
        class="mt-3.5 flex items-center gap-2.5 rounded-xl bg-panel px-3.5 py-2.5 ring-1 ring-white/[0.08] focus-within:ring-white/20"
      >
        <Icon name="link" size={14} class="text-muted" />
        <input
          bind:this={inputEl}
          bind:value={text}
          oninput={() => void resolve()}
          type="text"
          spellcheck="false"
          placeholder="https://open.spotify.com/playlist/..."
          aria-label={t("Spotify bağlantısı")}
          class="w-full bg-transparent text-[13px] text-ink placeholder-faint outline-none"
        />
      </div>

      <div class="mt-3.5" aria-live="polite">
        {#if busy}
          <div class="h-[108px] animate-pulse rounded-2xl bg-white/[0.04]"></div>
        {:else if errorText}
          <div class="rounded-xl bg-red-500/10 px-3 py-2 text-xs text-red-300 ring-1 ring-red-400/20">
            {errorText}
          </div>
        {:else if target}
          {#if target.blend}
            <BlendInvite id={target.id} invitation={target.blend} onDone={close} />
          {:else if target.jam}
            <JamInvite token={target.id} jam={target.jam} onDone={close} />
          {:else}
            <LinkCard {target} onDone={close} />
          {/if}
        {/if}
      </div>
    </div>
  </div>
{/if}
