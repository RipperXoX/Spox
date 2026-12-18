export type LayoutProfile = "classic" | "compact" | "zen";
export type PlayerPosition = "bottom" | "top";

class AppSettingsStore {
  layout = $state<LayoutProfile>("classic");
  playerPosition = $state<PlayerPosition>("bottom");
  ecoMode = $state(false);
  commandPaletteOpen = $state(false);
  isPlaying = $state(false);

  setLayout(profile: LayoutProfile) {
    this.layout = profile;
  }

  toggleEcoMode() {
    this.ecoMode = !this.ecoMode;
  }

  togglePlayerPosition() {
    this.playerPosition = this.playerPosition === "bottom" ? "top" : "bottom";
  }

  toggleCommandPalette() {
    this.commandPaletteOpen = !this.commandPaletteOpen;
  }

  togglePlayback() {
    this.isPlaying = !this.isPlaying;
  }
}

export const appState = new AppSettingsStore();
