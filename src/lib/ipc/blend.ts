/** Blends: playlists that Spotify makes from what two or more people listen to. */

import { invoke } from "@tauri-apps/api/core";

export interface BlendMember {
  uri: string;
  name: string;
  imageUrl: string | null;
}

export interface BlendInvitation {
  /** `waiting` is the user's own invitation, which nobody has taken yet. */
  state: "waiting" | "open" | "joined" | "full" | "gone";
  title: string;
  subtitle: string;
  inviter: BlendMember | null;
  members: BlendMember[];
  playlistUri: string | null;
}

export interface Blend {
  members: BlendMember[];
  inviteLink: string | null;
  /** How well the tastes fit, in the words of Spotify. */
  taste: {
    title: string;
    detail: string;
    /** Short previews that Spotify plays with the story. */
    introAudio: string | null;
    songAudio: string | null;
    songImage: string | null;
  } | null;
}

/** Resolves to the link of a new invitation. */
export function createBlend(): Promise<string> {
  return invoke("create_blend");
}

/** Resolves to the address of the playlist. */
export function joinBlend(invitationId: string): Promise<string> {
  return invoke("join_blend", { invitationId });
}

/** `null` for a playlist that is not a Blend. */
export function getBlend(playlistId: string): Promise<Blend | null> {
  return invoke("get_blend", { playlistId });
}

export function renameBlend(playlistId: string, name: string): Promise<void> {
  return invoke("rename_blend", { playlistId, name });
}

export function leaveBlend(playlistId: string): Promise<void> {
  return invoke("leave_blend", { playlistId });
}
