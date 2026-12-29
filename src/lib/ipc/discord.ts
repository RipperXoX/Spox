/** Discord: the song on the profile of the user, and friends who join a Jam from there. */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "./commands";

/** Somebody on Discord who asks to join the Jam. */
export interface JoinRequest {
  id: string;
  name: string;
  imageUrl: string | null;
}

/** What the user lets others see. */
export interface DiscordShows {
  song: boolean;
  /** Friends can join an open Jam. */
  jam: boolean;
}

export async function getDiscordShows(): Promise<DiscordShows> {
  return isTauriRuntime() ? invoke("get_discord_shows") : { song: false, jam: false };
}

export async function setDiscordShows(shows: DiscordShows): Promise<void> {
  if (isTauriRuntime()) await invoke("set_discord_shows", { ...shows });
}

/** Pauses Discord for Eco without changing the user's setting. */
export async function setDiscordRpcPaused(paused: boolean): Promise<void> {
  if (isTauriRuntime()) await invoke("set_discord_rpc_paused", { paused });
}

/** The key of the Jam the user pressed join for on Discord. It is given once. */
export async function takeDiscordJoin(): Promise<string | null> {
  return isTauriRuntime() ? invoke("take_discord_join") : null;
}

export async function getDiscordRequests(): Promise<JoinRequest[]> {
  return isTauriRuntime() ? invoke("get_discord_requests") : [];
}

export function answerDiscordRequest(userId: string, mayJoin: boolean): Promise<void> {
  return invoke("answer_discord_request", { userId, mayJoin });
}

export async function listenDiscordJoin(handler: () => void): Promise<UnlistenFn> {
  return isTauriRuntime() ? listen("spox://discord-join", () => handler()) : () => {};
}

export async function listenDiscordRequests(handler: (requests: JoinRequest[]) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<JoinRequest[]>("spox://discord-requests", (e) => handler(e.payload));
}
