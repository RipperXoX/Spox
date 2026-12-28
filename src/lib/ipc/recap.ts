/** Spox Özeti: a week, a month or a year of listening. */

import { invoke } from "@tauri-apps/api/core";
import type { TopArtist, TopTrack } from "./commands";

export type RecapSpan = "week" | "month" | "year";

export interface Recap {
  /** Year-month-day, both included. */
  firstDay: string;
  lastDay: string;
  hasEarlier: boolean;
  minutes: number;
  plays: number;
  artists: number;
  songs: number;
  topTracks: TopTrack[];
  topArtists: TopArtist[];
  /** Seconds heard in the songs that began in each hour of the day. */
  byHour: number[];
  activeDays: number;
  longestStreak: number;
}

/** `back` is how many weeks, months or years ago. */
export function getRecap(span: RecapSpan, back: number): Promise<Recap> {
  return invoke("get_recap", { span, back });
}

/** Resolves to the path of the picture in the download folder. */
export function saveRecapImage(name: string, png: string): Promise<string> {
  return invoke("save_recap_image", { name, png });
}
