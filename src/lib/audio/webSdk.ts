/**
 * Ultra-lightweight Official Spotify Web Playback SDK engine (~20-25 MB RAM, single window).
 *
 * Uses Edge WebView2's built-in Widevine EME DRM (no second browser window, no React web app).
 * Only loaded when:
 * 1) Native `librespot` hits Spotify's server-side `error audio key 0 1` restriction, OR
 * 2) The user manually selects "Uyumlu (Resmi DRM)" in Settings.
 *
 * Uses zero RAM / zero network when inactive.
 */

import { getSdkOauthToken, type PlaybackState, type TrackItem } from "../ipc/commands";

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

export interface WebSdkCallbacks {
  onReady: (deviceId: string) => void;
  onStateChanged: (playback: PlaybackState | null, queue: TrackItem[]) => void;
  onError: (message: string) => void;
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

let sdkScriptPromise: Promise<void> | null = null;

function ensureSdkLoaded(): Promise<void> {
  if (typeof window === "undefined") {
    return Promise.reject(new Error("Web ortamı mevcut değil"));
  }
  if (window.Spotify?.Player) {
    return Promise.resolve();
  }
  if (sdkScriptPromise) {
    return sdkScriptPromise;
  }
  sdkScriptPromise = new Promise<void>((resolve, reject) => {
    const timeout = setTimeout(() => {
      sdkScriptPromise = null;
      reject(new Error("Spotify Web Playback SDK yüklenemedi (zaman aşımı)."));
    }, 15_000);

    window.onSpotifyWebPlaybackSDKReady = () => {
      clearTimeout(timeout);
      resolve();
    };

    const existing = document.getElementById("spox-spotify-sdk");
    if (existing) existing.remove();
    const script = document.createElement("script");
    script.id = "spox-spotify-sdk";
    script.src = "https://sdk.scdn.co/spotify-player.js";
    script.async = true;
    script.onerror = () => {
      clearTimeout(timeout);
      sdkScriptPromise = null;
      reject(new Error("Spotify Web Playback SDK indirilemedi."));
    };
    document.head.appendChild(script);
  });
  return sdkScriptPromise;
}

function sliderToSdkVolume(percent: number): number {
  const norm = Math.max(0, Math.min(100, percent)) / 100;
  if (norm === 0) return 0;
  // librespot uses a logarithmic mixer + loudness normalization (~-5 dB headroom),
  // while Web SDK outputs un-normalized linear gain; cubic * 0.55 aligns perceived loudness.
  return Math.pow(norm, 3.0) * 0.55;
}

export class WebPlaybackSdkEngine {
  private player: SpotifyPlayerInstance | null = null;
  private initPromise: Promise<string> | null = null;
  deviceId: string | null = null;
  ready = false;
  volumePercent = 70;

  async start(initialVolumePercent: number, callbacks: WebSdkCallbacks): Promise<string> {
    if (this.ready && this.deviceId) {
      return this.deviceId;
    }
    if (this.initPromise) {
      return this.initPromise;
    }

    this.volumePercent = Math.max(0, Math.min(100, initialVolumePercent));

    this.initPromise = (async () => {
      // Fast pre-flight scope check so shared Client ID 429 fails immediately with clear guidance
      // instead of hanging silently for 15 seconds.
      const initialToken = await getSdkOauthToken();
      if (!initialToken) {
        this.initPromise = null;
        throw new Error("Oturum belirteci alınamadı. Lütfen yeniden giriş yapın.");
      }

      try {
        const probe = await fetch(
          "https://api.spotify.com/v1/melody/v1/check_scope?scope=web-playback",
          { headers: { Authorization: `Bearer ${initialToken}` } }
        );
        if (probe.status === 429) {
          this.initPromise = null;
          throw new Error(
            "Uyumlu (Resmi DRM) motoru için aşağıdan kendi ücretsiz Spotify Developer Client ID'nizi girin (ortak kimlik Web SDK'da 429 hız limitine takılıyor)."
          );
        }
        if (probe.status === 401 || probe.status === 403) {
          this.initPromise = null;
          throw new Error(
            "Web Playback yetkisi (streaming) eksik veya hesap Premium değil. Çıkış yapıp tekrar giriş yapın."
          );
        }
      } catch (e) {
        if (e instanceof Error && (e.message.includes("Client ID") || e.message.includes("Premium"))) {
          throw e;
        }
      }

      await ensureSdkLoaded();
      if (!window.Spotify?.Player) {
        this.initPromise = null;
        throw new Error("Spotify.Player başlatılamadı.");
      }

      return await new Promise<string>((resolve, reject) => {
        let settled = false;
        const fail = (msg: string) => {
          callbacks.onError(msg);
          if (!settled) {
            settled = true;
            this.initPromise = null;
            reject(new Error(msg));
          }
        };

        const timeout = setTimeout(() => {
          fail("Web Playback SDK hazır olamadı (DRM veya ağ zaman aşımı).");
        }, 15_000);

        const player = new window.Spotify!.Player({
          name: "Spox Web",
          volume: sliderToSdkVolume(this.volumePercent),
          getOAuthToken: (cb) => {
            void getSdkOauthToken()
              .then((tok) => cb(tok))
              .catch(() => cb(""));
          },
        });

        player.addListener("ready", ({ device_id }) => {
          clearTimeout(timeout);
          this.deviceId = device_id;
          this.ready = true;
          callbacks.onReady(device_id);
          if (!settled) {
            settled = true;
            resolve(device_id);
          }
        });

        player.addListener("not_ready", () => {
          this.ready = false;
        });

        player.addListener("initialization_error", ({ message }) => {
          clearTimeout(timeout);
          fail(`Web SDK başlatma hatası (DRM): ${message}`);
        });

        player.addListener("authentication_error", ({ message }) => {
          clearTimeout(timeout);
          fail(`Web SDK oturum hatası: ${message}`);
        });

        player.addListener("account_error", ({ message }) => {
          clearTimeout(timeout);
          fail(`Web SDK hesap hatası (Premium gerekli): ${message}`);
        });

        player.addListener("playback_error", ({ message }) => {
          if (/no list was loaded/i.test(message)) return;
          callbacks.onError(`Web SDK oynatma hatası: ${message}`);
        });

        player.addListener("player_state_changed", (st) => {
          if (!st || !st.track_window?.current_track) {
            callbacks.onStateChanged(null, []);
            return;
          }
          const track = sdkTrackToItem(st.track_window.current_track);
          const nextQueue = (st.track_window.next_tracks ?? []).map(sdkTrackToItem);
          callbacks.onStateChanged(
            {
              isPlaying: !st.paused,
              progressMs: st.position ?? 0,
              device: {
                id: this.deviceId,
                name: "Spox Web",
                deviceType: "Computer",
                isActive: true,
                volumePercent: this.volumePercent,
              },
              track,
            },
            nextQueue
          );
        });

        this.player = player;
        void player.connect().then((ok) => {
          if (!ok) {
            clearTimeout(timeout);
            fail("Web Playback SDK bağlantısı kurulamadı.");
          }
        });
      });
    })();

    return this.initPromise;
  }

  stop() {
    this.player?.disconnect();
    this.player = null;
    this.deviceId = null;
    this.ready = false;
    this.initPromise = null;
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
