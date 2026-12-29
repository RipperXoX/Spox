import { errorMessage } from "../errorMessage";
import { t } from "../i18n";
import {
  getJam,
  getJamMusic,
  joinJam,
  leaveJam,
  listenJam,
  listenJamCommands,
  playInJam,
  removeFromJam,
  removeJamSong,
  setJamSongsOnly,
  startJam,
  tellJam,
  type Jam,
  type JamMember,
  type JamMusic,
  type JamPick,
} from "../ipc/together";
import { actOf, additions, comings, onlyGuest, type JamAct, type JamActKind } from "../jamActs";
import { appState } from "./app.svelte";
import { spotifyStore } from "./spotify.svelte";
import { tabsStore } from "./tabs.svelte";

/// The device that plays tells Spotify a moment later what it did.
const SETTLE_MS = 900;
const LOOK_EVERY_MS = 8_000;
const ACTS_KEPT = 60;
/// A player that has not begun by then was not handed the music.
const HANDOVER_MS = 12_000;

class JamStore {
  current = $state<Jam | null>(null);
  music = $state.raw<JamMusic | null>(null);
  /// What people did since Spox knows of the Jam, the latest first.
  acts = $state.raw<JamAct[]>([]);
  busy = $state(false);

  /// Everybody who was there. A song stays in the queue when the one who added it goes.
  private people = new Map<string, JamMember>();
  private actCount = 0;
  private timer: ReturnType<typeof setInterval> | null = null;
  private lookSeq = 0;
  private handover: ReturnType<typeof setTimeout> | null = null;
  /// By the user, for themselves alone.
  private paused = false;
  /// One after the other: each is told with the queue as the one before left it.
  private removals: Promise<void> = Promise.resolve();
  private removing = 0;
  /// One of them did not work.
  private cameBack = false;

  /// Called once by the main window. The result ends it.
  watch(): () => void {
    void this.look();
    const ends = [
      listenJam(({ jam, news }) => {
        if (news === "kicked") spotifyStore.showToast(t("Jam'den çıkarıldın"));
        if (news === "ended") spotifyStore.showToast(t("Jam sona erdi"));
        this.set(jam);
      }),
      listenJamCommands((command) => void this.heard(command)),
    ];
    return () => {
      ends.forEach((end) => void end.then((stop) => stop()));
      if (this.timer) clearInterval(this.timer);
    };
  }

  /// It may have been joined on a phone while Spox was closed.
  async look() {
    try {
      this.set(await getJam());
    } catch {
      // What was known stays.
    }
  }

  async join(token: string) {
    // Until the song of the Jam is there, and also when it only plays at the host.
    const played = Boolean(spotifyStore.playback?.isPlaying && spotifyStore.playsHere);
    if (played) await spotifyStore.pauseExplicit();
    try {
      await this.enter(token, await spotifyStore.playerForJam());
      this.show();
    } catch (err) {
      if (played) void spotifyStore.playExplicit();
      throw err;
    }
  }

  private async enter(token: string, player: string | null | undefined) {
    const jam = await joinJam(token, player);
    this.set(jam);
    if (this.handover) clearTimeout(this.handover);
    this.handover = jam.playsHere ? setTimeout(() => void this.checkHandover(jam.id), HANDOVER_MS) : null;
    if (player !== undefined && !jam.isHost && !jam.playsHere) this.tellSilent();
  }

  /// The host plays and nothing is heard here: controlling the music there is better than nothing.
  private async checkHandover(id: string) {
    const isHeard = () => Boolean(spotifyStore.playback?.isPlaying && spotifyStore.playsHere);
    const isWaiting = () => this.current?.id === id && this.current.playsHere && !this.paused && !isHeard();
    if (!isWaiting()) return;
    await this.listen();
    if (!isWaiting() || !this.music?.isPlaying) return;
    await this.hear(false);
    this.tellSilent();
  }

  private tellSilent() {
    spotifyStore.showToast(t("Müzik burada çalınamadı, Jam'i başlatanın cihazından çalıyor"));
  }

  /// Spotify hands the music over once more, to whatever player is chosen by now.
  private async hear(here = true) {
    const token = this.current?.link?.split("/").pop();
    if (!token) return;
    this.paused = false;
    try {
      await this.enter(token, here ? await spotifyStore.playerForJam() : undefined);
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    }
  }

  async start() {
    await this.attempt(async () => {
      this.set(await startJam());
      this.show();
    });
  }

  /// Opens the pane of the Jam.
  show() {
    appState.rightPaneMode = "jam";
    tabsStore.openNowPlayingSplit();
  }

  async allowSongsOnly(songsOnly: boolean) {
    await this.attempt(async () => this.set(await setJamSongsOnly(songsOnly)));
  }

  async remove(member: JamMember) {
    await this.attempt(async () => {
      this.set(await removeFromJam(member.id));
      spotifyStore.showToast(t("{0} Jam'den çıkarıldı", member.name));
    });
  }

  async leave() {
    await this.attempt(async () => {
      await leaveJam();
      this.set(null);
    });
  }

  async tell(action: "toggle" | "next" | "prev") {
    const music = this.music;
    if (action === "toggle" && this.current?.playsHere) {
      this.paused = Boolean(spotifyStore.playback?.isPlaying);
      return spotifyStore.togglePlayPause();
    }
    const pauses = action === "toggle" && Boolean(music?.isPlaying);
    await this.attempt(async () => {
      await tellJam(action === "toggle" ? (pauses ? "pause" : "resume") : action);
      if (action === "toggle" && music) this.music = { ...music, isPlaying: !music.isPlaying };
      const kind = action === "next" ? "skipped" : action === "prev" ? "back" : pauses ? "paused" : "resumed";
      this.note(kind, this.me, music?.track?.name);
      setTimeout(() => void this.listen(), SETTLE_MS);
    });
  }

  /// The song is gone from the screen at once, and back if that did not work.
  removeSong(index: number): Promise<void> {
    const before = this.music;
    const song = before?.queue[index];
    if (!before || !song) return Promise.resolve();
    this.removing += 1;
    this.music = {
      ...before,
      queue: before.queue.filter((_, i) => i !== index),
      addedBy: before.addedBy.filter((_, i) => i !== index),
      queued: index < before.queued ? before.queued - 1 : before.queued,
    };
    const removal = this.removals.then(async () => {
      try {
        await removeJamSong(song.uri, index);
        this.note("removed", this.me, song.name);
      } catch (err) {
        this.cameBack = true;
        spotifyStore.showToast(errorMessage(err));
      }
      this.removing -= 1;
      if (this.removing) return;
      await this.listen(this.cameBack);
      this.cameBack = false;
      spotifyStore.queueVersion += 1;
    });
    this.removals = removal;
    return removal;
  }

  /// The person a song in the queue was added by.
  personOf(username: string | null | undefined): JamMember | null {
    if (!username || !this.current) return null;
    return (
      this.current.members.find((member) => member.username === username) ?? this.people.get(username) ?? null
    );
  }

  /// Reads the song that plays and what follows it. `known`: a song that is new here only came back.
  async listen(known = false) {
    const id = this.current?.id;
    if (!id) return;
    const seq = ++this.lookSeq;
    const music = await getJamMusic().catch(() => null);
    if (!music || this.current?.id !== id || seq !== this.lookSeq || this.removing) return;
    if (this.music && !known) {
      for (const { by, song } of additions(this.music, music)) this.note("added", this.personOf(by), song);
    }
    this.music = music;
  }

  get title(): string {
    const jam = this.current;
    if (jam?.isHost) return t("Senin Jam'in");
    const host = jam?.members.find((member) => member.isHost);
    return host ? t("{0} ile Jam", host.name) : "Jam";
  }

  private get me(): JamMember | null {
    return this.current?.members.find((member) => member.isMe) ?? null;
  }

  /// A guest used the player of the user.
  private async heard(command: string) {
    const jam = this.current;
    if (!jam?.isHost) return;
    const kind = actOf(command);
    const who = onlyGuest(jam);
    const before = (spotifyStore.playback?.track ?? this.music?.track)?.name;
    // What was skipped is known now, and what was started only when it plays.
    if (kind && kind !== "started") this.note(kind, who, before);
    await new Promise((done) => setTimeout(done, SETTLE_MS));
    await this.listen();
    if (kind === "started") this.note(kind, who, this.music?.track?.name);
    spotifyStore.queueVersion += 1;
  }

  private note(kind: JamActKind, who: JamMember | null, song: string | null | undefined = null) {
    const act = { key: ++this.actCount, at: Date.now(), kind, who, song: song ?? null };
    this.acts = [act, ...this.acts].slice(0, ACTS_KEPT);
  }

  private set(jam: Jam | null) {
    const before = this.current;
    if (jam?.id !== before?.id) {
      this.music = null;
      this.acts = [];
      this.people.clear();
    } else if (jam && before) {
      const { joined, left } = comings(before, jam);
      left.forEach((member) => this.note("left", member));
      joined.forEach((member) => this.note("joined", member));
    }
    jam?.members.forEach((member) => this.people.set(member.username, member));
    this.current = jam;
    // What a guest adds from any page goes to the others as well.
    spotifyStore.guest =
      jam && !jam.isHost
        ? { add: (uris) => this.add(uris), play: (what) => this.play(what), hear: (here) => this.hear(here) }
        : null;
    // Rust does the same with its own player.
    if (!jam && before?.playsHere && !before.isHost && spotifyStore.audioEngineMode !== "native") {
      void spotifyStore.pauseExplicit();
    }
    if (!jam && appState.rightPaneMode === "jam") appState.rightPaneMode = "friends";
    if (jam && !this.timer) {
      this.timer = setInterval(() => {
        if (!document.hidden) void this.listen();
      }, LOOK_EVERY_MS);
    } else if (!jam && this.timer) {
      clearInterval(this.timer);
      this.timer = null;
    }
    if (jam && jam.id !== before?.id) void this.listen();
  }

  private async play(what: JamPick) {
    await playInJam(what);
    setTimeout(() => void this.listen(), SETTLE_MS);
  }

  private async add(uris: string[]) {
    await tellJam("add", uris);
    setTimeout(() => void this.listen(), SETTLE_MS);
  }

  private async attempt(action: () => Promise<void>) {
    if (this.busy) return;
    this.busy = true;
    try {
      await action();
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      this.busy = false;
    }
  }
}

export const jamStore = new JamStore();
