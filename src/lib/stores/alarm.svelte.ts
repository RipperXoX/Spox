import { errorMessage } from "../errorMessage";
import { t } from "../i18n";
import {
  alarmAnswered,
  getAlarm,
  listenAlarm,
  listenAlarmChanges,
  setAlarm,
  snoozeAlarm,
  takeRingingAlarm,
  type Alarm,
  type AlarmView,
} from "../ipc/alarm";
import { spotifyStore } from "./spotify.svelte";

export const SNOOZE_MINUTES = 10;
const QUIET = 6;
/** The way from quiet to the chosen volume. */
const RISE_STEPS = 45;
const RISE_EVERY_MS = 2000;
const LOOK_FOR_MUSIC = 25;

class AlarmStore {
  view = $state.raw<AlarmView>({ alarm: null, nextAt: null });
  /// Set from the ringing until the user answers.
  ringing = $state.raw<Alarm | null>(null);
  private rise: ReturnType<typeof setInterval> | null = null;
  /// The volume from before it rang, and how often the user had chosen one by then.
  private before = { volume: 0, picks: 0 };

  /// Called once by the main window. The result ends it.
  watch(): () => void {
    void getAlarm()
      .then((view) => (this.view = view))
      .catch(() => {});
    const ends = [
      listenAlarm(() => void this.ring()),
      listenAlarmChanges((view) => (this.view = view)),
    ];
    // Spox may have opened this window for it.
    void this.ring();
    return () => {
      this.stopRise();
      ends.forEach((end) => void end.then((stop) => stop()));
    };
  }

  async save(alarm: Alarm): Promise<boolean> {
    try {
      this.view = await setAlarm(alarm);
      return true;
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
      return false;
    }
  }

  private async ring() {
    const alarm = await takeRingingAlarm().catch(() => null);
    if (!alarm) return;
    this.ringing = alarm;
    this.before = { volume: 0, picks: 0 };
    if (spotifyStore.playback?.isPlaying) {
      void alarmAnswered();
      return;
    }
    const start = alarm.gentle ? Math.min(QUIET, alarm.volume) : alarm.volume;
    await this.untilSignedIn();
    this.before = { volume: spotifyStore.lastVolume, picks: spotifyStore.volumePicks };
    await spotifyStore.changeVolume(start, { remember: false });
    await spotifyStore.playContext(alarm.uri, true);
    if (alarm.gentle) this.startRise(start, alarm.volume);
    // Until it is heard, the engine may still have to step in.
    for (let i = 0; i < LOOK_FOR_MUSIC && this.ringing === alarm; i++) {
      if (spotifyStore.playback?.isPlaying && !spotifyStore.errorMessage) {
        void alarmAnswered();
        return;
      }
      await new Promise((done) => setTimeout(done, 1000));
    }
  }

  /// A window that has just opened first finds out who the user is.
  private async untilSignedIn() {
    for (let i = 0; i < 20 && !spotifyStore.isAuthenticated; i++) {
      await new Promise((done) => setTimeout(done, 500));
    }
  }

  private startRise(from: number, to: number) {
    this.stopRise();
    let step = 0;
    let last = from;
    const pick = spotifyStore.volumePicks;
    this.rise = setInterval(() => {
      step += 1;
      // The user has chosen a volume.
      if (spotifyStore.volumePicks !== pick || step > RISE_STEPS) return this.stopRise();
      const next = Math.round(from + ((to - from) * step) / RISE_STEPS);
      if (next === last) return;
      last = next;
      void spotifyStore.changeVolume(next, { remember: false });
    }, RISE_EVERY_MS);
  }

  private stopRise() {
    if (this.rise) clearInterval(this.rise);
    this.rise = null;
  }

  private answer() {
    this.ringing = null;
    void alarmAnswered();
  }

  keepPlaying() {
    this.answer();
  }

  async turnOff() {
    this.stopRise();
    this.answer();
    await spotifyStore.pauseExplicit();
    // Otherwise the next song would be as quiet as the alarm just was.
    const { volume, picks } = this.before;
    if (volume > 0 && picks === spotifyStore.volumePicks) {
      await spotifyStore.changeVolume(volume, { remember: false });
    }
  }

  async snooze() {
    await this.turnOff();
    try {
      this.view = await snoozeAlarm(SNOOZE_MINUTES);
      spotifyStore.showToast(t("{0} dakika sonra yeniden çalacak", SNOOZE_MINUTES));
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    }
  }
}

export const alarmStore = new AlarmStore();
