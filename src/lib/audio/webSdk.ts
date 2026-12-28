/**
 * Ultra-lightweight Official Spotify Web Playback SDK engine (~20-25 MB RAM, single window).
 *
 * Uses Edge WebView2's built-in Widevine EME DRM (no second browser window, no React web app).
 * Only loaded when:
 * 1) Native `librespot` hits Spotify's server-side `error audio key 0 1` restriction, OR
 * 2) The user manually selects "Uyumlu" in Settings.
 *
 * Loaded on first play. `stop()` removes the SDK and its iframe again and asks the browser to
 * free memory, because only then does it end its DRM process (about 90 MB in all).
 */

import { t } from "../i18n";
import { freeBrowserMemory, getSdkOauthToken, type TrackItem } from "../ipc/commands";
import type { OfficialPlayer, OfficialPlayerCallbacks } from "./officialPlayer";

interface SdkImage {
  url: string;
  height?: number;
  width?: number;
}

interface SdkArtist {
  name: string;
  uri: string;
}

interface SdkTrack {
  id: string | null;
  uri: string;
  name: string;
  duration_ms: number;
  artists: SdkArtist[];
  album: {
    uri: string;
    name: string;
    images: SdkImage[];
  };
}

interface SdkPlaybackState {
  paused: boolean;
  position: number;
  duration: number;
  shuffle: boolean;
  repeat_mode: 0 | 1 | 2;
  track_window: {
    current_track: SdkTrack | null;
    next_tracks: SdkTrack[];
  };
}

interface SpotifyPlayerInstance {
  connect(): Promise<boolean>;
  disconnect(): void;
  addListener(event: "ready" | "not_ready", cb: (data: { device_id: string }) => void): void;
  addListener(
    event: "initialization_error" | "authentication_error" | "account_error" | "playback_error",
    cb: (data: { message: string }) => void
  ): void;
  addListener(event: "player_state_changed", cb: (state: SdkPlaybackState | null) => void): void;
  togglePlay(): Promise<void>;
  pause(): Promise<void>;
  resume(): Promise<void>;
  seek(positionMs: number): Promise<void>;
  previousTrack(): Promise<void>;
  nextTrack(): Promise<void>;
  setVolume(volume: number): Promise<void>;
  getVolume(): Promise<number>;
  activateElement?(): Promise<void>;
}

declare global {
  interface Window {
    Spotify?: {
      Player: new (opts: {
        name: string;
        getOAuthToken: (cb: (token: string) => void) => void;
        volume?: number;
      }) => SpotifyPlayerInstance;
    };
    onSpotifyWebPlaybackSDKReady?: () => void;
  }
}

function sdkTrackToItem(t: SdkTrack): TrackItem {
  const bestImg =
    [...(t.album?.images ?? [])].sort((a, b) => (b.width ?? 0) - (a.width ?? 0))[0]?.url ?? null;
  const id = t.id || t.uri.split(":").pop() || t.uri;
  return {
    id,
    uri: t.uri,
    name: t.name,
    artists: (t.artists ?? []).map((a) => a.name),
    artistUris: (t.artists ?? []).map((a) => a.uri),
    albumName: t.album?.name ?? "",
    albumUri: t.album?.uri ?? null,
    albumImageUrl: bestImg,
    durationMs: t.duration_ms ?? 0,
    explicit: false,
  };
}

const SDK_ORIGIN = "https://sdk.scdn.co";
const READY_TIMEOUT_MS = 15_000;

let sdkScriptPromise: Promise<void> | null = null;
let sdkScriptTimeout: ReturnType<typeof setTimeout> | undefined;

function unloadSdk() {
  clearTimeout(sdkScriptTimeout);
  sdkScriptPromise = null;
  document.getElementById("spox-spotify-sdk")?.remove();
  for (const frame of document.querySelectorAll("iframe")) {
    if (frame.src.startsWith(SDK_ORIGIN)) frame.remove();
  }
  delete window.Spotify;
  delete window.onSpotifyWebPlaybackSDKReady;
}

function ensureSdkLoaded(): Promise<void> {
  if (typeof window === "undefined") {
    return Promise.reject(new Error(t("Web ortamı mevcut değil")));
  }
  if (window.Spotify?.Player) {
    return Promise.resolve();
  }
  if (sdkScriptPromise) {
    return sdkScriptPromise;
  }
  sdkScriptPromise = new Promise<void>((resolve, reject) => {
    sdkScriptTimeout = setTimeout(() => {
      sdkScriptPromise = null;
      reject(new Error(t("Spotify Web Playback SDK yüklenemedi (zaman aşımı).")));
    }, READY_TIMEOUT_MS);

    window.onSpotifyWebPlaybackSDKReady = () => {
      clearTimeout(sdkScriptTimeout);
      resolve();
    };

    const existing = document.getElementById("spox-spotify-sdk");
    if (existing) existing.remove();
    const script = document.createElement("script");
    script.id = "spox-spotify-sdk";
    script.src = `${SDK_ORIGIN}/spotify-player.js`;
    script.async = true;
    script.onerror = () => {
      clearTimeout(sdkScriptTimeout);
      sdkScriptPromise = null;
      reject(new Error(t("Spotify Web Playback SDK indirilemedi.")));
    };
    document.head.appendChild(script);
  });
  return sdkScriptPromise;
}

function sliderToSdkVolume(percent: number): number {
  const norm = Math.max(0, Math.min(100, percent)) / 100;
  if (norm === 0) return 0;
  // Matches librespot's 45 dB log mixer + +4 dB pregain loudness curve.
  return Math.pow(norm, 2.2) * 0.85;
}

export class WebPlaybackSdkEngine implements OfficialPlayer {
  readonly name = "Spox Web";
  private player: SpotifyPlayerInstance | null = null;
  private initPromise: Promise<string> | null = null;
  /** Changes with every start and stop, so late callbacks of an old player are ignored. */
  private run = 0;
  private cancelStart: (() => void) | null = null;
  private lastState: { positionMs: number; durationMs: number; playing: boolean; at: number } | null =
    null;
  deviceId: string | null = null;
  ready = false;
  volumePercent = 70;

  start(initialVolumePercent: number, callbacks: OfficialPlayerCallbacks): Promise<string> {
    if (this.initPromise) return this.initPromise;
    this.volumePercent = Math.max(0, Math.min(100, initialVolumePercent));
    const run = ++this.run;
    this.initPromise = this.connect(run, callbacks).catch((e) => {
      if (run === this.run) this.stop();
      throw e;
    });
    return this.initPromise;
  }

  private assertCurrent(run: number) {
    if (run !== this.run) throw new Error(t("Web SDK durduruldu."));
  }

  private async connect(run: number, callbacks: OfficialPlayerCallbacks): Promise<string> {
    // Fast pre-flight scope check so shared Client ID 429 fails immediately with clear guidance
    // instead of hanging silently for 15 seconds.
    const initialToken = await getSdkOauthToken();
    if (!initialToken) {
      throw new Error(t("Oturum belirteci alınamadı. Lütfen yeniden giriş yapın."));
    }
    const probe = await fetch(
      "https://api.spotify.com/v1/melody/v1/check_scope?scope=web-playback",
      { headers: { Authorization: `Bearer ${initialToken}` } }
    ).catch(() => null);
    if (probe?.status === 429) {
      throw new Error(
        t("Uyumlu motor için Ayarlar > Gelişmiş'ten kendi ücretsiz Spotify kimliğini (Client ID) bağla.")
      );
    }
    if (probe?.status === 401 || probe?.status === 403) {
      throw new Error(
        t("Web Playback yetkisi (streaming) eksik veya hesap Premium değil. Çıkış yapıp tekrar giriş yapın.")
      );
    }
    this.assertCurrent(run);

    await ensureSdkLoaded();
    this.assertCurrent(run);
    const Player = window.Spotify?.Player;
    if (!Player) throw new Error(t("Spotify.Player başlatılamadı."));

    return await new Promise<string>((resolve, reject) => {
      const current = () => run === this.run;
      const timeout = setTimeout(() => {
        fail(t("Web Playback SDK hazır olamadı (DRM veya ağ zaman aşımı)."));
      }, READY_TIMEOUT_MS);
      this.cancelStart = () => {
        clearTimeout(timeout);
        reject(new Error(t("Web SDK durduruldu.")));
      };
      const fail = (message: string) => {
        clearTimeout(timeout);
        if (!current()) return;
        callbacks.onError(message);
        // Only matters while starting: a settled promise ignores it.
        reject(new Error(message));
        if (this.ready) lost();
      };

      const lost = () => {
        this.ready = false;
        if (this.lastState) {
          // Playback does not get further than this without a connection.
          this.lastState = { ...this.lastState, positionMs: this.positionMs ?? 0, playing: false };
        }
        callbacks.onLost();
      };

      const player = new Player({
        name: this.name,
        volume: sliderToSdkVolume(this.volumePercent),
        getOAuthToken: (cb) => {
          void getSdkOauthToken()
            .then((tok) => cb(tok))
            .catch(() => cb(""));
        },
      });
      this.player = player;

      player.addListener("ready", ({ device_id }) => {
        clearTimeout(timeout);
        if (!current()) return;
        this.deviceId = device_id;
        this.ready = true;
        callbacks.onReady(device_id);
        resolve(device_id);
      });

      player.addListener("not_ready", () => {
        if (current()) lost();
      });

      player.addListener("initialization_error", ({ message }) => {
        fail(t("Web SDK başlatma hatası (DRM): {0}", message));
      });
      player.addListener("authentication_error", ({ message }) => {
        fail(t("Web SDK oturum hatası: {0}", message));
      });
      player.addListener("account_error", ({ message }) => {
        fail(t("Web SDK hesap hatası (Premium gerekli): {0}", message));
      });
      player.addListener("playback_error", ({ message }) => {
        if (!current() || /no list was loaded/i.test(message)) return;
        callbacks.onError(t("Web SDK oynatma hatası: {0}", message));
      });

      player.addListener("player_state_changed", (st) => {
        if (!current()) return;
        if (!st || !st.track_window?.current_track) {
          this.lastState = null;
          callbacks.onStateChanged(null, []);
          return;
        }
        this.lastState = {
          positionMs: st.position ?? 0,
          durationMs: st.duration ?? 0,
          playing: !st.paused,
          at: performance.now(),
        };
        const track = sdkTrackToItem(st.track_window.current_track);
        const nextQueue = (st.track_window.next_tracks ?? []).map(sdkTrackToItem);
        callbacks.onStateChanged(
          {
            isPlaying: !st.paused,
            progressMs: st.position ?? 0,
            device: {
              id: this.deviceId,
              name: this.name,
              deviceType: "Computer",
              isActive: true,
              volumePercent: this.volumePercent,
            },
            track,
          },
          nextQueue
        );
      });

      void player.connect().then((ok) => {
        if (!ok) fail(t("Web Playback SDK bağlantısı kurulamadı."));
      });
    });
  }

  get positionMs(): number | null {
    const st = this.lastState;
    if (!st) return null;
    const elapsed = st.playing ? performance.now() - st.at : 0;
    return Math.round(Math.min(st.positionMs + elapsed, st.durationMs || Infinity));
  }

  stop() {
    this.run += 1;
    this.cancelStart?.();
    this.cancelStart = null;
    const hadPlayer = this.player !== null;
    this.player?.disconnect();
    this.player = null;
    this.lastState = null;
    this.deviceId = null;
    this.ready = false;
    this.initPromise = null;
    unloadSdk();
    // Without this, the DRM process and its 70 MB stay for up to a minute.
    if (hadPlayer) freeBrowserMemory();
  }

  async togglePlay() {
    await this.player?.activateElement?.();
    await this.player?.togglePlay();
  }

  async pause() {
    await this.player?.pause();
  }

  async resume() {
    await this.player?.activateElement?.();
    await this.player?.resume();
  }

  async next() {
    await this.player?.nextTrack();
  }

  async previous() {
    await this.player?.previousTrack();
  }

  async seek(ms: number) {
    await this.player?.seek(Math.max(0, Math.round(ms)));
  }

  async setVolume(percent: number) {
    this.volumePercent = Math.max(0, Math.min(100, Math.round(percent)));
    await this.player?.setVolume(sliderToSdkVolume(this.volumePercent));
  }
}

export const webSdkEngine = new WebPlaybackSdkEngine();
