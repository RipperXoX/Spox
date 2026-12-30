<script lang="ts">
  import { locale, t } from "../i18n";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { alarmStore, SNOOZE_MINUTES } from "../stores/alarm.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  let now = $state(new Date());

  $effect(() => {
    if (!alarmStore.ringing) return;
    now = new Date();
    const id = setInterval(() => (now = new Date()), 5000);
    return () => clearInterval(id);
  });

  const track = $derived(spotifyStore.playback?.track);
</script>

{#if alarmStore.ringing}
  <div class="fixed inset-0 z-[80] flex items-center justify-center bg-black/70 p-6 backdrop-blur-md">
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="alarm-now"
      class="spox-pop-enter w-full max-w-sm rounded-3xl bg-raised p-7 text-center shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
    >
      <span class="mx-auto flex h-11 w-11 items-center justify-center rounded-full bg-accent/15 text-accent-soft">
        <Icon name="alarm" size={20} />
      </span>
      <div id="alarm-now" class="mt-4 text-6xl font-semibold tracking-tight text-ink tabular-nums">
        {now.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}
      </div>
      <p class="mt-2 text-sm text-mid">{t("Günaydın")}</p>
      <p dir="auto" class="mt-4 truncate text-[12.5px] text-dim">
        {track ? `${track.name} · ${track.artists.join(", ")}` : alarmStore.ringing.name}
      </p>
      <button type="button" class="{PRIMARY} mt-6 w-full !py-2.5 !text-[13px]" onclick={() => alarmStore.keepPlaying()}>
        {t("Uyandım, çalmaya devam et")}
      </button>
      <div class="mt-2 grid grid-cols-2 gap-2">
        <button type="button" class="{BUTTON} !py-2.5" onclick={() => void alarmStore.snooze()}>
          {t("{0} dk ertele", SNOOZE_MINUTES)}
        </button>
        <button type="button" class="{BUTTON} !py-2.5" onclick={() => void alarmStore.turnOff()}>
          {t("Müziği durdur")}
        </button>
      </div>
    </div>
  </div>
{/if}
