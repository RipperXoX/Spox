/** Listening together: along with a followed person, and in a Jam. */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime, type QueueState, type TrackItem } from "./commands";

export interface Along {
  userUri: string;
  userName: string;
  userImageUrl: string | null;
  trackUri: string;
  /** The song is over and the person has not gone on to another one. */
  waiting: boolean;
}

export interface AlongSong {
  track: TrackItem;
  positionMs: number;
  /** The user just chose the person. */
  asked: boolean;
}

export async function getListenAlong(): Promise<Along | null> {
  return isTauriRuntime() ? invoke("get_listen_along") : null;
}

export function listenAlong(userUri: string): Promise<Along> {
  return invoke("listen_along", { userUri });
}

/** The user started a song, or a list when there is none. Resolves to false when that ended it. */
export function pickedWhileAlong(trackUri: string | undefined): Promise<boolean> {
  return invoke("picked_while_along", { trackUri });
}

export function stopListeningAlong(): Promise<void> {
  return invoke("stop_listening_along");
}

export async function listenAlongChanges(handler: (along: Along | null) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<Along | null>("spox://along", (e) => handler(e.payload));
}

/** Songs the page has to play, one after the other. */
export async function listenAlongSongs(handler: (song: AlongSong) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<AlongSong>("spox://along-song", (e) => handler(e.payload));
}

/** Jams: listening together with a shared queue. */

export interface JamMember {
  id: string;
  /** What a song in the queue knows them by. */
  username: string;
  name: string;
  imageUrl: string | null;
  isHost: boolean;
  isMe: boolean;
}

export interface Jam {
  id: string;
  /** The user started it. */
  isHost: boolean;
  members: JamMember[];
  /** Lets others in. */
  link: string | null;
  /** Guests may add songs and nothing else. */
  songsOnly: boolean;
  /** A guest hears the music on a device of their own, and not only at the host. */
  playsHere: boolean | null;
}

/** The song that plays, and what follows it. */
export interface JamMusic extends QueueState {
  track: TrackItem | null;
  trackAddedBy: string | null;
  isPlaying: boolean;
}

export async function getJam(): Promise<Jam | null> {
  return isTauriRuntime() ? invoke("get_jam") : null;
}

/**
 * `token` is the key in the link. The music plays on `deviceId` as well, which is null for the engine
 * of Spox. With undefined it plays at the host only.
 */
export function joinJam(token: string, deviceId: string | null | undefined): Promise<Jam> {
  return invoke("join_jam", { token, deviceId: deviceId ?? null, listens: deviceId !== undefined });
}

/** What a guest starts for everybody: a list, or songs, from `trackUri` on. */
export interface JamPick {
  contextUri?: string;
  uris?: string[];
  trackUri?: string;
  shuffle?: boolean;
}

export function playInJam({ contextUri, uris, trackUri, shuffle }: JamPick): Promise<void> {
  return invoke("play_in_jam", { contextUri, uris, trackUri, shuffle });
}

/** What the player has to leave to a Jam while the user is a guest. */
export interface GuestOfJam {
  add(uris: string[]): Promise<void>;
  play(what: JamPick): Promise<void>;
  /** Starts the music of the Jam here once more, or with false only at the host. */
  hear(here?: boolean): Promise<void>;
}

/** Starts one on the device that plays, or resolves to the one that is open. */
export function startJam(): Promise<Jam> {
  return invoke("start_jam");
}

export function setJamSongsOnly(songsOnly: boolean): Promise<Jam | null> {
  return invoke("set_jam_songs_only", { songsOnly });
}

export function removeFromJam(memberId: string): Promise<Jam | null> {
  return invoke("remove_from_jam", { memberId });
}

/** A path in which each point is 1 by 1, on a square of `size`. */
export function getQrCode(text: string): Promise<{ size: number; path: string }> {
  return invoke("get_qr_code", { text });
}

/** Ends it for everybody when the user started it. */
export function leaveJam(): Promise<void> {
  return invoke("leave_jam");
}

export function tellJam(
  action: "pause" | "resume" | "next" | "prev" | "add",
  trackUris?: string[]
): Promise<void> {
  return invoke("tell_jam", { action, trackUris });
}

/** Takes a song out of the queue of the Jam. `index` is its place in `JamMusic.queue`. */
export function removeJamSong(trackUri: string, index: number): Promise<void> {
  return invoke("remove_jam_song", { trackUri, index });
}

export function getJamMusic(): Promise<JamMusic> {
  return invoke("get_jam_music");
}

/** What a guest asks the player for while the user is the host, in the words of Spotify Connect. */
export async function listenJamCommands(handler: (command: string) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<string>("spox://jam-command", (e) => handler(e.payload));
}

export async function listenJam(
  handler: (change: { jam: Jam | null; news: "ended" | "kicked" | null }) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ jam: Jam | null; news: "ended" | "kicked" | null }>("spox://jam", (e) => handler(e.payload));
}
