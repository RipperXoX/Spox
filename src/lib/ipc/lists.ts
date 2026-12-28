/** Copies of playlists, cleaning them up and lists that fill themselves. */

import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime, type PlaylistSummary, type TrackItem } from "./commands";

export interface ListedSong {
  uri: string;
  name: string;
  artists: string[];
  album: string;
  durationMs: number;
  addedAt: number | null;
}

/** `at` is the place in the whole list, which also holds what Spox does not show. */
export type FoundSong = ListedSong & { at: number };

export interface Findings {
  checked: number;
  /** The same recording more than once. */
  repeats: FoundSong[][];
  /** Live, remix, remaster and the like of one song. */
  versions: FoundSong[][];
  unplayable: FoundSong[];
}

export interface PlaylistSnapshot {
  id: number;
  /** In seconds. */
  takenAt: number;
  count: number;
  first: boolean;
  added: ListedSong[];
  removed: ListedSong[];
  /** The songs stayed, their order did not. */
  moved: boolean;
}

export interface BackedUpPlaylist {
  playlistId: string;
  name: string;
  takenAt: number;
  count: number;
}

export interface RestoredPlaylist {
  playlist: PlaylistSummary;
  added: number;
  skipped: number;
  problem: string | null;
}

export function findPlaylistClutter(playlistId: string): Promise<Findings> {
  return invoke("find_playlist_clutter", { playlistId });
}

/** `fresh` takes a copy of the list as it is now first. */
export function getPlaylistSnapshots(
  playlistId: string,
  name: string,
  fresh: boolean
): Promise<PlaylistSnapshot[]> {
  return invoke("get_playlist_snapshots", { playlistId, name, fresh });
}

export async function getBackedUpPlaylists(): Promise<BackedUpPlaylist[]> {
  return isTauriRuntime() ? invoke("get_backed_up_playlists") : [];
}

export async function getPlaylistBackupsEnabled(): Promise<boolean> {
  return isTauriRuntime() ? invoke("get_playlist_backups_enabled") : true;
}

export function setPlaylistBackupsEnabled(enabled: boolean): Promise<void> {
  return invoke("set_playlist_backups_enabled", { enabled });
}

export function restorePlaylistSnapshot(snapshotId: number): Promise<RestoredPlaylist> {
  return invoke("restore_playlist_snapshot", { snapshotId });
}

export function restorePlaylistFile(text: string): Promise<RestoredPlaylist> {
  return invoke("restore_playlist_file", { text });
}

/** Resolves to the path of the file in the download folder. */
export function exportPlaylist(playlistId: string, name: string, csv: boolean): Promise<string> {
  return invoke("export_playlist", { playlistId, name, csv });
}

export function showDownloadedFile(path: string): Promise<void> {
  return invoke("show_downloaded_file", { path });
}

export type SmartRule = "forgotten" | "mostPlayed" | "rediscover" | "new";
export type SmartPeriod =
  | "days7"
  | "days30"
  | "days90"
  | "days180"
  | "days365"
  | "thisMonth"
  | "thisYear"
  | "all";

export interface SmartList {
  id: string;
  /** Empty when it is called after its rule. */
  name: string;
  rule: SmartRule;
  period: SmartPeriod;
  likedOnly: boolean;
  limit: number;
  /** The playlist on Spotify that Spox keeps the same. */
  playlistId?: string | null;
}

export async function getSmartLists(): Promise<SmartList[]> {
  return isTauriRuntime() ? invoke("get_smart_lists") : [];
}

export function getSmartListTracks(list: SmartList): Promise<TrackItem[]> {
  return invoke("get_smart_list_tracks", { list });
}

export function saveSmartList(list: SmartList): Promise<SmartList[]> {
  return invoke("save_smart_list", { list });
}

export function deleteSmartList(id: string): Promise<SmartList[]> {
  return invoke("delete_smart_list", { id });
}

export function linkSmartList(
  id: string,
  name: string
): Promise<{ lists: SmartList[]; playlist: PlaylistSummary }> {
  return invoke("link_smart_list", { id, name });
}

export function unlinkSmartList(id: string): Promise<SmartList[]> {
  return invoke("unlink_smart_list", { id });
}
