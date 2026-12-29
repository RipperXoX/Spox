import { t } from "./i18n";
import type { Blend, BlendMember } from "./ipc/blend";
import type { TrackItem } from "./ipc/commands";

type Taste = Blend["taste"] | undefined;

/** Spotify only gives the sentence, such as "Your taste match is 90%". */
export function percentOf(taste: Taste): number | null {
  const found = taste?.title.match(/%\s*(\d{1,3})|(\d{1,3})\s*%/);
  const value = Number(found?.[1] ?? found?.[2] ?? NaN);
  return value >= 0 && value <= 100 ? value : null;
}

/** The number in words. Spotify writes in the language of the account, Spox in that of the app. */
export function verdictOf(taste: Taste): string {
  const percent = percentOf(taste);
  if (percent === null) return taste?.title ?? "";
  if (percent >= 85) return t("Kulaklarınız neredeyse aynı");
  if (percent >= 70) return t("Müzikte çok iyi anlaşıyorsunuz");
  if (percent >= 50) return t("Ortak çok şarkınız var");
  if (percent >= 30) return t("Birbirinize yeni şarkılar açıyorsunuz");
  return t("Zıt kutuplar birbirini çeker");
}

/** The song in `The song that brings you two together is "Eksik"` or `…: Gitsem Diyorum`. */
export function songOf(taste: Taste): string {
  const text = taste?.detail.trim() ?? "";
  const quoted = text.match(/["“”„«](.+)["“”»]/);
  if (quoted) return quoted[1].trim();
  const at = text.indexOf(": ");
  return at > 0 ? text.slice(at + 2).trim() : "";
}

/** Finds that song among those of the list. It is there on most days. */
export function findSong(tracks: TrackItem[], name: string): TrackItem | undefined {
  const wanted = name.toLocaleLowerCase();
  if (!wanted) return undefined;
  const named = (track: TrackItem) => track.name.toLocaleLowerCase();
  return (
    tracks.find((track) => named(track) === wanted) ??
    tracks.find((track) => named(track).startsWith(wanted) || wanted.startsWith(named(track)))
  );
}

/** How many of the songs come from whom, the most first. Empty when the list does not tell. */
export function sharesOf(tracks: TrackItem[], members: BlendMember[]): { person: BlendMember; songs: number }[] {
  const shares = members.map((person) => {
    const id = person.uri.split(":").pop();
    return { person, songs: tracks.filter((track) => track.addedById === id).length };
  });
  return shares.filter((share) => share.songs > 0).length > 1 ? shares.sort((a, b) => b.songs - a.songs) : [];
}
