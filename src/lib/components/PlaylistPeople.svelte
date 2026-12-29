<script module lang="ts">
  import type { ProfilePerson } from "../ipc/commands";

  /** So that the names are there at once when a list is opened again. */
  const known = new Map<string, ProfilePerson[]>();
</script>

<script lang="ts">
  import { t } from "../i18n";
  import { cachedCoverUrl, getPlaylistPeople } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    playlistId: string;
    /** Shown while the people are not known, and for a list of one person. */
    ownerText: string;
    details: string;
    /** Known from elsewhere, so nothing is asked for. */
    members?: ProfilePerson[];
    /** Another value asks for the people again. */
    version: unknown;
  }

  let { playlistId, ownerText, details, members, version }: Props = $props();

  const FACES = 5;
  const NAMES = 3;

  let found = $state<ProfilePerson[]>([]);
  const people = $derived(members ?? found);

  $effect(() => {
    void version;
    const id = playlistId;
    found = known.get(id) ?? [];
    let closed = false;
    getPlaylistPeople(id)
      .then((all) => {
        known.set(id, all);
        if (!closed) found = all;
      })
      .catch(() => {});
    return () => (closed = true);
  });

  const shared = $derived(people.length > 1);

  function openPerson(person: ProfilePerson) {
    const id = person.uri.slice(person.uri.lastIndexOf(":") + 1);
    if (id === spotifyStore.user?.id) {
      tabsStore.openTab({ id: "profile", title: t("Profil"), kind: "profile" });
    } else {
      tabsStore.openUserProfileTab({ id, name: person.name });
    }
  }
</script>

{#if shared}
  <div class="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-mid">
    <div class="flex -space-x-1.5">
      {#each people.slice(0, FACES) as person (person.uri)}
        <button
          type="button"
          onclick={() => openPerson(person)}
          class="flex h-6 w-6 items-center justify-center overflow-hidden rounded-full bg-raised text-mid ring-2 ring-panel transition-transform hover:z-10 hover:scale-110"
          title={person.name}
          aria-label={t("{0} profilini aç", person.name)}
        >
          {#if person.imageUrl}
            <img src={cachedCoverUrl(person.imageUrl, 24)} alt="" class="h-full w-full object-cover" />
          {:else}
            <Icon name="user" size={12} />
          {/if}
        </button>
      {/each}
    </div>
    <span title={people.map((p) => p.name).join(", ")}>
      {#each people.slice(0, NAMES) as person, i (person.uri)}{i === 0
          ? ""
          : i === people.length - 1
            ? t(" ve ")
            : ", "}<button
          type="button"
          onclick={() => openPerson(person)}
          class="font-medium text-soft hover:text-white hover:underline">{person.name}</button
        >{/each}{people.length > NAMES ? t(" ve {0} kişi daha", people.length - NAMES) : ""}{details
        ? ` • ${details}`
        : ""}
    </span>
  </div>
{:else}
  <p class="mt-1 text-xs text-mid">{[ownerText, details].filter(Boolean).join(" • ") || t("Çalma Listesi")}</p>
{/if}
