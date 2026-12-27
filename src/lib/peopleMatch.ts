import type { ProfilePerson, SearchResults } from "./ipc/commands";

/** Lower case without accents, so "mukerrem" is the same as "Mükerrem". */
function fold(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/ı/g, "i")
    .trim();
}

/**
 * Whether a search was for a person: someone has exactly this name and nothing else is called so.
 * Without the second half, every artist's name would bring up accounts named after the artist.
 */
export function isSearchForPerson(
  query: string,
  people: ProfilePerson[],
  others: Pick<SearchResults, "tracks" | "artists" | "albums" | "playlists">
): boolean {
  const wanted = fold(query);
  if (!wanted) return false;
  const isNamed = (person: ProfilePerson) =>
    fold(person.name) === wanted || fold(person.uri.split(":").pop() ?? "") === wanted;
  if (!people.some(isNamed)) return false;
  return ![...others.tracks, ...others.artists, ...others.albums, ...others.playlists].some((item) =>
    fold(item.name).includes(wanted)
  );
}
