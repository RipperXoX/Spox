<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import {
    getSoloistSettings,
    setSoloistSettings,
    type SoloistLoudness,
    type SoloistQuality,
    type SoloistSettings,
  } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  const QUALITIES: { value: SoloistQuality; label: string }[] = [
    { value: "auto", label: t("Otomatik") },
    { value: "normal", label: t("Normal") },
    { value: "high", label: t("Yüksek") },
    { value: "very_high", label: t("Çok yüksek") },
    { value: "lossless", label: t("Kayıpsız") },
  ];
  const LOUDNESS: { value: SoloistLoudness; label: string }[] = [
    { value: "auto", label: t("Otomatik") },
    { value: "off", label: t("Kapalı") },
    { value: "quiet", label: t("Kısık") },
    { value: "normal", label: t("Normal") },
    { value: "loud", label: t("Yüksek#ses") },
  ];
  /** Several clicks in a row restart Soloist once. */
  const RESTART_AFTER_MS = 600;

  let settings = $state<SoloistSettings>({ quality: "auto", loudness: "auto", exclusive: false });
  let ready = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;

  onMount(() => {
    void getSoloistSettings().then((saved) => {
      settings = saved;
      ready = true;
    });
    return () => {
      if (timer) void apply();
    };
  });

  function change(next: Partial<SoloistSettings>) {
    settings = { ...settings, ...next };
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void apply(), RESTART_AFTER_MS);
  }

  async function apply() {
    if (timer) clearTimeout(timer);
    timer = null;
    try {
      const warning = await setSoloistSettings($state.snapshot(settings));
      if (warning) spotifyStore.showToast(t("Kalite Spotify'a bildirilemedi: {0}", warning));
      await spotifyStore.restartSoloist();
    } catch (err) {
      spotifyStore.showToast(t("Soloist'in ayarı kaydedilemedi: {0}", errorMessage(err)));
    }
  }
</script>

<SettingRow
  title={t("Ses kalitesi")}
  badge={spotifyStore.soloistQuality ? t("Şu an: {0}", spotifyStore.soloistQuality) : t("Deneysel")}
  hint={t("Kayıpsız ses hesabının desteğine bağlıdır. Daha önce dinlediğin şarkılar eski kalitesiyle çalabilir. Bu seçim deneyseldir, gerçekten çalan kalite başlığın yanında yazar.")}
>
  <Segmented
    label={t("Soloist'in ses kalitesi")}
    value={settings.quality}
    options={QUALITIES}
    disabled={!ready}
    onSelect={(quality) => change({ quality })}
  />
</SettingRow>
<SettingRow title={t("Ses düzeyini eşitle")} hint={t("Şarkıların ses yüksekliğini birbirine yaklaştırır.")}>
  <Segmented
    label={t("Ses düzeyini eşitle")}
    value={settings.loudness}
    options={LOUDNESS}
    disabled={!ready}
    onSelect={(loudness) => change({ loudness })}
  />
</SettingRow>
<SettingRow
  title={t("Ses aygıtını tek başına kullan")}
  hint={t("Ses sisteme karışmadan aygıta gider. Şarkı çalarken diğer uygulamaların sesi kesilebilir.")}
>
  <Toggle
    checked={settings.exclusive}
    label={t("Ses aygıtını tek başına kullan")}
    disabled={!ready}
    onToggle={() => change({ exclusive: !settings.exclusive })}
  />
</SettingRow>
