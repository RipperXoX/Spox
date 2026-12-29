import { errorMessage } from "../errorMessage";
import { t } from "../i18n";
import { getSleepTimer, listenSleepTimer, setSleepTimer, sleepAfterSong } from "../ipc/commands";
import { spotifyStore } from "./spotify.svelte";

class SleepTimerStore {
  private ticker: ReturnType<typeof setInterval> | null = null;
  private unlisten: (() => void) | null = null;
  endsAt = $state<number | null>(null);
  minutesLeft = $state<number>(0);
  /// The song still has to play to its end.
  afterSong = $state(false);
  private songEndsAt: number | null = null;

  /// Rust runs the timer: this page is gone once Spox is closed to the tray.
  async set(minutes: number | null) {
    try {
      this.show(await setSleepTimer(minutes ?? 0));
      spotifyStore.showToast(minutes ? t("Uyku zamanlayıcısı: {0} dk", minutes) : t("Uyku zamanlayıcısı kapatıldı"));
    } catch (err) {
      spotifyStore.errorMessage = errorMessage(err);
    }
  }

  async setAfterSong() {
    this.show(null);
    this.afterSong = true;
    this.songEndsAt = null;
    try {
      if (spotifyStore.playsInEngine) await sleepAfterSong(null);
      else await this.followSong();
      spotifyStore.showToast(t("Bu şarkı bitince müzik duracak"));
    } catch (err) {
      this.afterSong = false;
      spotifyStore.errorMessage = errorMessage(err);
    }
  }

  /// Another player does not tell Rust when its song is over. Called with everything that changes it.
  async followSong() {
    if (!this.afterSong || spotifyStore.playsInEngine) return;
    const { track, isPlaying, progressMs } = spotifyStore.playback ?? {};
    const left = track && isPlaying ? track.durationMs - (progressMs ?? 0) - 500 : null;
    const endsAt = left === null ? Infinity : Date.now() + left;
    if (this.songEndsAt !== null && Math.abs(endsAt - this.songEndsAt) < 1200) return;
    if (endsAt === this.songEndsAt) return;
    this.songEndsAt = endsAt;
    // While it is paused nothing has to end. A day is as good as never.
    await sleepAfterSong(left ?? 86_400_000);
  }

  show(endsAt: number | null) {
    this.afterSong = false;
    if (this.ticker) clearInterval(this.ticker);
    this.ticker = null;
    this.endsAt = endsAt;
    this.minutesLeft = 0;
    if (!endsAt) return;
    const tick = () => {
      this.minutesLeft = Math.max(0, Math.ceil((endsAt - Date.now()) / 60_000));
    };
    tick();
    this.ticker = setInterval(tick, 15_000);
  }

  async follow() {
    this.unlisten ??= await listenSleepTimer(() => {
      this.show(null);
      if (spotifyStore.playback?.isPlaying) void spotifyStore.pauseExplicit();
      spotifyStore.showToast(t("Uyku zamanlayıcısı doldu — oynatma duraklatıldı"));
    });
    this.show(await getSleepTimer());
  }
}

export const sleepTimer = new SleepTimerStore();
