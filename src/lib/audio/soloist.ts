/**
 * Plays through Soloist, Spotify's own small player (about 10 MB idle, 40 MB while playing).
 * Rust runs it in the background and passes its messages on, so the music also plays on without
 * this window.
 */

import { t } from "../i18n";
import {
  listenSoloist,
  sendToSoloist,
  startSoloist,
  stopSoloist,
  type RepeatMode,
  type SoloistEntity,
  type SoloistMessage,
  type SoloistPosition,
  type TrackItem,
} from "../ipc/commands";
import type { OfficialPlayer, OfficialPlayerCallbacks } from "./officialPlayer";

const SIGN_IN_TIMEOUT_MS = 12_000;
const HOLD_VOLUME_MS = 5_000;

function coverUrl(entity: SoloistEntity | undefined): string | null {
  const covers = entity?.decorations.visual_identity?.cover ?? [];
  return (covers.find((c) => c.size === "large") ?? covers.at(-1))?.url ?? null;
}

function toTrack(entity: SoloistEntity): TrackItem {
  const { identity, parent, creators, playback } = entity.decorations;
  return {
    id: entity.uri.split(":").pop() ?? entity.uri,
    uri: entity.uri,
    name: identity?.name ?? "",
    artists: (creators ?? []).map((c) => c.entity.decorations.identity?.name ?? ""),
    artistUris: (creators ?? []).map((c) => c.entity.uri),
    albumName: parent?.entity.decorations.identity?.name ?? "",
    albumUri: parent?.entity.uri ?? null,
    albumImageUrl: coverUrl(entity) ?? coverUrl(parent?.entity),
    durationMs: playback?.duration_ms ?? 0,
    explicit: playback?.content_ratings?.includes("explicit") ?? false,
  };
}

const TIERS: Record<string, string> = {
  low: t("Düşük"),
  normal: t("Normal"),
  high: t("Yüksek"),
  very_high: t("Çok yüksek"),
  lossless: t("Kayıpsız"),
};

function describeQuality(quality: SoloistMessage["audio_quality"]): string | null {
  const tier = TIERS[quality?.tier ?? ""];
  if (!tier) return null;
  return quality?.source_bit_depth ? `${tier} (${quality.source_bit_depth} bit)` : tier;
}

class SoloistEngine implements OfficialPlayer {
  readonly name = "Spox Soloist";
  deviceId: string | null = null;
  ready = false;

  /** Changes with every start and stop, so late messages of an old run are ignored. */
  private run = 0;
  private startPromise: Promise<string> | null = null;
  private signedIn: (() => void) | null = null;
  private cancelStart: ((reason: Error) => void) | null = null;
  private unlisten: (() => void) | null = null;

  private track: TrackItem | null = null;
  private playing = false;
  private active = false;
  private position: SoloistPosition | null = null;
  private volumePercent = 0;
  /** Right after signing in, Soloist brings back its last session with the volume of that time. */
  private heldVolume: { percent: number; until: number } | null = null;
  private shuffle = false;
  private repeatMode: RepeatMode = "off";
  private queue: TrackItem[] = [];
  /** What really plays, as Soloist says it. */
  quality: string | null = null;

  start(volumePercent: number, callbacks: OfficialPlayerCallbacks): Promise<string> {
    if (this.startPromise) return this.startPromise;
    const run = ++this.run;
    this.startPromise = this.connect(run, volumePercent, callbacks).catch((e) => {
      if (run === this.run) this.stop();
      throw e;
    });
    return this.startPromise;
  }

  private async connect(
    run: number,
    volumePercent: number,
    callbacks: OfficialPlayerCallbacks
  ): Promise<string> {
    const assertCurrent = () => {
      if (run !== this.run) throw new Error(t("Soloist durduruldu."));
    };
    const signedIn = new Promise<void>((resolve, reject) => {
      this.signedIn = resolve;
      this.cancelStart = reject;
    });
    signedIn.catch(() => {});

    const unlisten = await listenSoloist((message) => {
      if (run === this.run) this.receive(message, callbacks);
    });
    if (run !== this.run) unlisten();
    assertCurrent();
    this.unlisten = unlisten;

    const status = await startSoloist(volumePercent);
    assertCurrent();
    if (!status.loggedIn) {
      const timeout = setTimeout(
        () =>
          this.cancelStart?.(
            new Error(t("Soloist Spotify hesabına bağlanamadı. İnternetini kontrol et veya Ayarlar > Gelişmiş'te \"Hesabı bağla\"ya bas."))
          ),
        SIGN_IN_TIMEOUT_MS
      );
      await signedIn.finally(() => clearTimeout(timeout));
      assertCurrent();
    }
    if (!status.deviceId) throw new Error(t("Soloist cihaz kimliğini bildirmedi."));
    this.deviceId = status.deviceId;
    this.ready = true;
    callbacks.onReady(status.deviceId);
    // One that kept playing in the tray may have been changed from a phone, so it keeps its volume.
    if (!status.loggedIn) {
      await this.setVolume(volumePercent);
      this.heldVolume = { percent: Math.round(volumePercent), until: Date.now() + HOLD_VOLUME_MS };
    }
    await sendToSoloist("get_state");
    await sendToSoloist("get_queue");
    return status.deviceId;
  }

  private receive(message: SoloistMessage, callbacks: OfficialPlayerCallbacks) {
    if (message.type === "auth_state" && message.logged_in) this.signedIn?.();
    if (message.type === "stopped" || (message.type === "auth_state" && !message.logged_in)) {
      const error = message.error ?? t("Soloist'in Spotify oturumu kapandı.");
      if (this.ready) {
        // The song does not get further than this.
        const at = this.positionMs ?? 0;
        this.position = { position_ms: at, timestamp_ms: Date.now(), speed: 0 };
        this.ready = false;
        callbacks.onError(error);
        callbacks.onLost();
      } else if (message.type === "stopped") {
        this.cancelStart?.(new Error(error));
      }
      return;
    }

    if (message.type === "error") {
      console.warn("Soloist:", message.message);
      return;
    }

    const wasActive = this.active;
    if (message.type === "playback_state") {
      this.track = message.item?.uri ? toTrack(message.item) : null;
      this.playing = message.status === "playing" || message.status === "buffering";
      this.quality = this.track ? describeQuality(message.audio_quality) : null;
    }
    if (message.position) {
      // A clock that runs ahead of this computer's would hold the song back.
      const at = Math.min(message.position.timestamp_ms, Date.now());
      this.position = { ...message.position, timestamp_ms: at };
    }
    if (message.volume !== undefined) {
      const held = this.heldVolume;
      if (held && Date.now() < held.until && message.volume !== held.percent) {
        void sendToSoloist("set_volume", { volume: held.percent }).catch(() => {});
        this.volumePercent = held.percent;
      } else {
        this.volumePercent = message.volume;
      }
    }
    if (message.is_active !== undefined) this.active = message.is_active;
    if (message.options) {
      this.shuffle = message.options.shuffle;
      this.repeatMode = message.options.repeat;
    }
    if (message.upcoming) this.queue = message.upcoming.map((entry) => toTrack(entry.item));

    if (!this.active) {
      if (wasActive) callbacks.onMovedAway?.();
      return;
    }
    if (!this.track) return;
    callbacks.onStateChanged(
      {
        isPlaying: this.playing,
        progressMs: this.positionMs ?? 0,
        device: {
          id: this.deviceId,
          name: this.name,
          deviceType: "Computer",
          isActive: true,
          volumePercent: this.volumePercent,
        },
        track: this.track,
      },
      this.queue,
      { shuffle: this.shuffle, repeatMode: this.repeatMode }
    );
  }

  get isPlaying(): boolean {
    return this.active && this.playing;
  }

  get positionMs(): number | null {
    if (!this.track || !this.position) return null;
    const { position_ms, timestamp_ms, speed } = this.position;
    const now = position_ms + (Date.now() - timestamp_ms) * speed;
    return Math.round(Math.max(0, Math.min(now, this.track.durationMs || Infinity)));
  }

  stop() {
    this.run += 1;
    this.cancelStart?.(new Error(t("Soloist durduruldu.")));
    this.cancelStart = null;
    this.signedIn = null;
    this.unlisten?.();
    this.unlisten = null;
    this.startPromise = null;
    this.deviceId = null;
    this.ready = false;
    this.track = null;
    this.playing = false;
    this.active = false;
    this.position = null;
    this.heldVolume = null;
    this.quality = null;
    this.queue = [];
    void stopSoloist();
  }

  togglePlay() {
    return this.playing ? this.pause() : this.resume();
  }

  pause() {
    return sendToSoloist("pause");
  }

  resume() {
    return sendToSoloist("play");
  }

  next() {
    return sendToSoloist("skip_next");
  }

  previous() {
    return sendToSoloist("skip_prev");
  }

  seek(positionMs: number) {
    return sendToSoloist("seek", { position_ms: Math.max(0, Math.round(positionMs)) });
  }

  setVolume(percent: number) {
    this.heldVolume = null;
    return sendToSoloist("set_volume", { volume: Math.max(0, Math.min(100, Math.round(percent))) });
  }

  setShuffle(enabled: boolean) {
    return sendToSoloist("set_shuffle", { enabled });
  }

  async setRepeat(mode: RepeatMode) {
    // Turning one of them on needs the other one off first.
    if (mode !== "context") await sendToSoloist("set_repeat_context", { enabled: false });
    if (mode !== "track") await sendToSoloist("set_repeat_track", { enabled: false });
    if (mode === "context") await sendToSoloist("set_repeat_context", { enabled: true });
    if (mode === "track") await sendToSoloist("set_repeat_track", { enabled: true });
  }

  addToQueue(trackUri: string) {
    return sendToSoloist("add_to_queue", { uri: trackUri });
  }
}

export const soloistEngine = new SoloistEngine();
