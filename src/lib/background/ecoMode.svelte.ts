import { untrack } from "svelte";
import { t } from "../i18n";
import { setEcoQuality } from "../ipc/commands";
import { setDiscordRpcPaused } from "../ipc/discord";
import { appState, type RightPaneMode } from "../stores/app.svelte";
import { tabsStore } from "../stores/tabs.svelte";

export function followEcoMode(onBattery: () => boolean | null) {
  // Keep `.eco-mode` synchronized on <html> so overlays (F11, modals) also get Eco CSS optimizations.
  $effect(() => {
    if (typeof document === "undefined") return;
    document.documentElement.classList.toggle("eco-mode", appState.calm);
  });

  // Eco actions. Each one follows its own switch, also when that is flipped while Eco is on or
  // when Spox starts with Eco on. None of them overwrites a setting the user chose.
  $effect(() => {
    void setEcoQuality(appState.ecoMode && appState.ecoLowerBitrate).catch(() => {});
  });

  $effect(() => {
    void setDiscordRpcPaused(appState.ecoMode && appState.ecoPauseDiscord).catch(() => {});
  });

  $effect(() => {
    const zen = appState.ecoMode && appState.ecoAutoZen;
    untrack(() => appState.setEcoZen(zen));
  });

  let paneBeforeEco: RightPaneMode | null = null;
  $effect(() => {
    const minimal = appState.ecoMode && appState.ecoMinimalPanels;
    untrack(() => {
      if (minimal) {
        paneBeforeEco = appState.rightPaneMode;
        appState.rightPaneMode = "queue";
        if (tabsStore.activeTab?.kind === "lyrics") {
          tabsStore.openTab({ id: "home", title: t("Ana Sayfa"), kind: "home" });
        }
      } else if (paneBeforeEco) {
        if (appState.rightPaneMode === "queue") appState.rightPaneMode = paneBeforeEco;
        paneBeforeEco = null;
      }
    });
  });

  $effect(() => {
    const battery = onBattery();
    // Turning the switch on while already on battery counts too.
    void appState.ecoAutoBattery;
    if (battery !== null) untrack(() => appState.applyPowerSource(battery));
  });
}
