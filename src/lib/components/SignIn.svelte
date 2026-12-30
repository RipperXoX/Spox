<script lang="ts">
  import { t } from "../i18n";
  import { spotifyStore } from "../stores/spotify.svelte";

  /** What asks for the Spotify account, on the sign-in page and in the welcome. */
  let { title }: { title: string } = $props();

  const problem = $derived(spotifyStore.signInProblem ?? spotifyStore.errorMessage);
</script>

<div class="mx-auto flex w-full max-w-sm flex-col items-center text-center">
  <img src="/spox-icon.png" alt="" class="spox-rise h-16 w-16 rounded-[18px]" />
  <h1 class="spox-rise mt-6 text-[30px] leading-tight font-semibold tracking-[-0.03em] text-ink" style="--turn: 1;">{title}</h1>
  <p class="spox-rise mt-2 text-[13.5px] leading-relaxed text-mid" style="--turn: 2;">
    {t("Tarayıcın açılır, onayladıktan sonra buraya dönersin. Çalmak için Spotify Premium gerekir.")}
  </p>

  {#if problem}
    <div class="mt-5 w-full rounded-xl bg-red-500/10 px-3.5 py-2.5 text-start text-[12.5px] text-red-300">{problem}</div>
  {/if}

  <button
    type="button"
    onclick={() => void spotifyStore.login()}
    disabled={spotifyStore.loginBusy}
    class="spox-rise mt-7 flex h-12 w-full items-center justify-center gap-2.5 rounded-2xl bg-ink text-[14px] font-semibold text-inverse transition-transform hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60 disabled:hover:scale-100"
    style="--turn: 3;"
  >
    {spotifyStore.loginBusy ? t("Tarayıcıda onay bekleniyor...") : t("Spotify ile Giriş Yap")}
  </button>
  <p class="spox-rise mt-3.5 text-[11.5px] text-muted" style="--turn: 4;">
    {t("Oturum bilgilerin yalnızca bilgisayarının sistem anahtarlığında saklanır.")}
  </p>
</div>
