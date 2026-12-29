import "./app.css";
import { mount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { language, loadLanguage } from "./lib/i18n";
import { isTauriRuntime } from "./lib/ipc/commands";
import { hideBrowserMenu } from "./lib/itemMenu.svelte";

const isMiniView = new URLSearchParams(window.location.search).get("view") === "mini";

async function start() {
  hideBrowserMenu();
  await loadLanguage();
  if (isTauriRuntime()) void invoke("set_language", { language });
  const { default: Page } = isMiniView
    ? await import("./lib/components/MiniPlayer.svelte")
    : await import("./App.svelte");
  mount(Page, { target: document.getElementById("app")! });
}

void start();
