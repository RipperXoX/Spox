<script lang="ts">
  import { t } from "../i18n";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { retryConnection } from "../ipc/commands";

  const phase = $derived(spotifyStore.localEngine?.connection);

  const message = $derived.by(() => {
    switch (phase) {
      case "reconnecting":
        return t("Spotify bağlantısı koptu, yeniden bağlanıyor…");
      case "waiting_network":
        return t("İnternet bekleniyor. Bağlantı gelince kaldığı yerden devam edecek.");
      case "failed":
        return t("Spotify bağlantısı kurulamadı.");
      default:
        return null;
    }
  });

  const showRetry = $derived(phase === "reconnecting" || phase === "failed");
  const interrupted = $derived(phase === "reconnecting" || phase === "waiting_network");

  // Most reconnects take a moment only, and need no banner.
  let lasting = $state(false);
  $effect(() => {
    if (!interrupted) return;
    const timer = setTimeout(() => (lasting = true), 1500);
    return () => {
      clearTimeout(timer);
      lasting = false;
    };
  });

  const visible = $derived(phase === "failed" || (interrupted && lasting));

  function handleRetry() {
    retryConnection().catch(() => {});
  }
</script>

{#if visible && spotifyStore.isAuthenticated && message}
  <div
    role="status"
    class="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2 text-xs text-amber-200 ring-1 ring-amber-400/20"
  >
    <span>{message}</span>
    {#if showRetry}
      <button
        type="button"
        onclick={handleRetry}
        class="shrink-0 rounded-lg bg-amber-400/20 px-2.5 py-1 text-[11px] font-medium text-amber-100 transition-colors hover:bg-amber-400/30"
      >
        {t("Şimdi Dene")}
      </button>
    {/if}
  </div>
{/if}
