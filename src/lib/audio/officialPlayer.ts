import type { PlaybackState, RepeatMode, TrackItem } from "../ipc/commands";

export interface OfficialPlayerCallbacks {
  onReady: (deviceId: string) => void;
  /** Spotify no longer sees the player. */
  onLost: () => void;
  onStateChanged: (
    playback: PlaybackState | null,
    queue: TrackItem[],
    options?: { shuffle: boolean; repeatMode: RepeatMode }
  ) => void;
  /** The music moved to another device. */
  onMovedAway?: () => void;
  onError: (message: string) => void;
}

/** One of Spotify's own players. Both show up in Spotify's device list, where songs are sent. */
export interface OfficialPlayer {
  readonly name: string;
  readonly deviceId: string | null;
  readonly ready: boolean;
  /** Where the song is now. The page's own clock stands still while the window is hidden. */
  readonly positionMs: number | null;
  start(volumePercent: number, callbacks: OfficialPlayerCallbacks): Promise<string>;
  stop(): void;
  togglePlay(): Promise<void>;
  pause(): Promise<void>;
  resume(): Promise<void>;
  next(): Promise<void>;
  previous(): Promise<void>;
  seek(positionMs: number): Promise<void>;
  setVolume(percent: number): Promise<void>;
  /** Left out where these go through Spotify's servers instead. */
  setShuffle?(enabled: boolean): Promise<void>;
  setRepeat?(mode: RepeatMode): Promise<void>;
  addToQueue?(trackUri: string): Promise<void>;
}
