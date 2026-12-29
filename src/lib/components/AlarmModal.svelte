<script lang="ts">
  import { locale, t } from "../i18n";
  import { onMount } from "svelte";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import type { Alarm } from "../ipc/alarm";
  import { alarmStore } from "../stores/alarm.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import Toggle from "./Toggle.svelte";

  let { onClose }: { onClose: () => void } = $props();

  const DAYS = [t("Pzt"), t("Sal"), t("Çar"), t("Per"), t("Cum"), t("Cmt"), t("Paz")];
  const WEEKDAYS = [0, 1, 2, 3, 4];

  const saved = alarmStore.view.alarm;
  const two = (value: number) => String(value).padStart(2, "0");

  let time = $state(saved ? `${two(saved.hour)}:${two(saved.minute)}` : "08:00");
  let days = $state<number[]>(saved?.days ?? WEEKDAYS);
  let volume = $state(saved?.volume ?? 45);
  let gentle = $state(saved?.gentle ?? true);
  let uri = $state(saved?.uri ?? "");
  let busy = $state(false);

  const music = $derived.by(() => {
    const liked = spotifyStore.likedUri ? [{ uri: spotifyStore.likedUri, name: t("Beğenilen Şarkılar") }] : [];
    const lists = spotifyStore.playlists.map(({ uri, name }) => ({ uri, name }));
    const known = [...liked, ...lists];
    return !saved || known.some((item) => item.uri === saved.uri) ? known : [saved, ...known];
  });
  const chosen = $derived(music.find((item) => item.uri === uri) ?? music[0]);

  onMount(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function toggleDay(day: number) {
    days = days.includes(day) ? days.filter((d) => d !== day) : [...days, day].sort();
  }

  async function save(on: boolean) {
    const [hour, minute] = time.split(":").map(Number);
    if (!chosen || !Number.isInteger(hour) || !Number.isInteger(minute)) return;
    busy = true;
    const alarm: Alarm = { on, hour, minute, days, uri: chosen.uri, name: chosen.name, volume, gentle };
    const done = await alarmStore.save(alarm);
    busy = false;
    if (!done) return;
    const next = alarmStore.view.nextAt;
    const when = next
      ? new Date(next).toLocaleString(locale, { weekday: "long", hour: "2-digit", minute: "2-digit" })
      : "";
    spotifyStore.showToast(on ? t("Alarm kuruldu: {0}", when) : t("Alarm kapatıldı"));
    onClose();
  }
</script>

<div
  class="fixed inset-0 z-40 flex items-start justify-center overflow-y-auto bg-black/55 px-4 pt-24 pb-6 backdrop-blur-[2px]"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby="alarm-title"
    class="spox-pop-enter w-full max-w-md rounded-2xl bg-raised p-5 shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
  >
    <div class="flex items-center justify-between">
      <h2 id="alarm-title" class="text-base font-medium text-ink">{t("Müzikle Uyan")}</h2>
      <button
        type="button"
        onclick={onClose}
        class="flex h-7 w-7 items-center justify-center rounded-lg text-mid hover:bg-white/[0.08] hover:text-white"
        aria-label={t("Kapat")}
      >
        <Icon name="close" size={13} />
      </button>
    </div>

    <input
      type="time"
      bind:value={time}
      required
      aria-label={t("Alarm saati")}
      class="mt-4 w-full rounded-2xl bg-panel px-4 py-3 text-center text-4xl font-semibold tracking-tight text-ink tabular-nums outline-none ring-1 ring-white/[0.06] [color-scheme:dark] focus:ring-accent/45"
    />

    <div class="mt-3 grid grid-cols-7 gap-1" role="group" aria-label={t("Günler")}>
      {#each DAYS as name, day (day)}
        {@const active = days.includes(day)}
        <button
          type="button"
          aria-pressed={active}
          onclick={() => toggleDay(day)}
          class="rounded-xl py-2 text-[11.5px] font-medium transition-colors {active
            ? 'bg-accent/20 text-accent-soft'
            : 'bg-white/[0.05] text-mid hover:text-ink'}"
        >
          {name}
        </button>
      {/each}
    </div>
    <p class="mt-1.5 text-[11.5px] text-muted">
      {days.length === 0 ? t("Bir kez çalar.") : days.length === 7 ? t("Her gün çalar.") : t("Seçtiğin günlerde çalar.")}
    </p>

    <label class="mt-4 block text-[12px] font-medium text-dim">
      <span class="mb-1.5 block">{t("Ne çalsın?")}</span>
      <select
        value={chosen?.uri}
        onchange={(e) => (uri = e.currentTarget.value)}
        class="w-full rounded-xl bg-panel px-3 py-2 text-[13px] text-ink outline-none ring-1 ring-white/[0.06] focus:ring-accent/45"
      >
        {#each music as item (item.uri)}
          <option value={item.uri}>{item.name}</option>
        {/each}
      </select>
    </label>

    <label class="mt-4 block text-[12px] font-medium text-dim">
      <span class="mb-1.5 flex justify-between">
        <span>{t("Ses")}</span>
        <span class="text-muted tabular-nums">{t("%{0}", volume)}</span>
      </span>
      <input
        type="range"
        min="5"
        max="100"
        step="5"
        bind:value={volume}
        style="--progress: {((volume - 5) / 95) * 100}%;"
        class="spox-slider block w-full"
      />
    </label>

    <div class="mt-4 flex items-center justify-between gap-4">
      <div>
        <div class="text-[12.5px] font-medium text-ink">{t("Yavaşça yüksel")}</div>
        <div class="text-[11.5px] text-muted">{t("Kısık başlar, bir buçuk dakikada seçtiğin sese çıkar.")}</div>
      </div>
      <Toggle checked={gentle} label={t("Yavaşça yüksel")} onToggle={() => (gentle = !gentle)} />
    </div>

    <p class="mt-4 rounded-xl bg-white/[0.04] px-3 py-2 text-[11.5px] leading-relaxed text-mid">
      {t("Spox açık ya da sistem tepsisinde olmalı. Bilgisayar uykudaysa Windows izin verirse uyandırır, kapalıysa alarm çalmaz.")}
    </p>

    <div class="mt-5 flex justify-end gap-2">
      {#if saved?.on}
        <button type="button" disabled={busy} class="{BUTTON} !py-2" onclick={() => void save(false)}>
          {t("Alarmı kapat")}
        </button>
      {/if}
      <button type="button" disabled={busy || !chosen || !time} class="{PRIMARY} !py-2" onclick={() => void save(true)}>
        {saved?.on ? t("Kaydet") : t("Alarmı kur")}
      </button>
    </div>
  </div>
</div>
