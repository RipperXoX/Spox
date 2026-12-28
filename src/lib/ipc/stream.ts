/** Game mode, song requests of viewers, Twitch and Last.fm. */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime, type TrackItem } from "./commands";

export interface GameMode {
  enabled: boolean;
  /** How much of the volume is left in a game, in percent. */
  volume: number;
}

export async function getGameMode(): Promise<GameMode & { running: boolean }> {
  return isTauriRuntime() ? invoke("get_game_mode") : { enabled: false, volume: 100, running: false };
}

export function setGameMode(mode: GameMode): Promise<void> {
  return invoke("set_game_mode", { mode });
}

/** `volume` is set when the page has to change it, because the sound comes from the page. */
export async function listenGame(
  handler: (news: { running: boolean; volume: number | null }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ running: boolean; volume: number | null }>("spox://game", (e) => handler(e.payload));
}

export interface TwitchSettings {
  enabled: boolean;
  channel: string;
  command: string;
  /** Songs a person can ask for in an hour. */
  perPerson: number;
}

export interface SongRequest {
  id: number;
  user: string;
  source: "twitch" | "kick";
  track: TrackItem;
}

export interface TwitchView {
  settings: TwitchSettings;
  connection: "off" | "connecting" | "listening" | "noChannel";
}

export function getTwitch(): Promise<TwitchView> {
  return invoke("get_twitch");
}

export function setTwitch(settings: TwitchSettings): Promise<TwitchView> {
  return invoke("set_twitch", { settings });
}

export function getSongRequests(): Promise<SongRequest[]> {
  return invoke("get_song_requests");
}

/** Accepted ones are in the queue by now. Without an id all requests go. */
export function closeSongRequests(id: number | null, accepted: boolean): Promise<void> {
  return invoke("close_song_requests", { id, accepted });
}

/** A request that went straight into the queue. */
export async function listenQueuedRequests(
  handler: (request: { user: string; name: string }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ user: string; name: string }>("spox://song-request-queued", (e) => handler(e.payload));
}

export async function listenSongRequests(handler: (list: SongRequest[]) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SongRequest[]>("spox://song-requests", (e) => handler(e.payload));
}

export async function listenTwitch(handler: (view: TwitchView) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<TwitchView>("spox://twitch", (e) => handler(e.payload));
}

export interface LastfmView {
  /** Whose account it is. */
  name: string | null;
  /** Plays that did not go out yet. */
  waiting: number;
  error: string | null;
}

export async function getLastfm(): Promise<LastfmView> {
  return isTauriRuntime() ? invoke("get_lastfm") : { name: null, waiting: 0, error: null };
}

/** Opens Last.fm in the browser and resolves once the user has allowed it there. */
export function connectLastfm(key: string, secret: string): Promise<LastfmView> {
  return invoke("connect_lastfm", { key, secret });
}

export function cancelLastfm(): Promise<void> {
  return invoke("cancel_lastfm");
}

export function disconnectLastfm(): Promise<LastfmView> {
  return invoke("disconnect_lastfm");
}
