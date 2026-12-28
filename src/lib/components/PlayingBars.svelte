<script lang="ts">
  import { t } from "../i18n";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";

  let { class: extra = "" }: { class?: string } = $props();

  const moving = $derived(Boolean(spotifyStore.playback?.isPlaying) && !appState.calm);
</script>

<!-- In the colour of the text around them. They stand still while the song is paused. -->
<span
  class="spox-live-bars is-song {moving ? '' : 'is-still'} {extra}"
  role="img"
  aria-label={spotifyStore.playback?.isPlaying ? t("Şu an çalıyor") : t("Duraklatıldı")}
><i></i><i></i><i></i></span>
