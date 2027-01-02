import "./app.css";
import { mount } from "svelte";
import { keepTheBeat } from "./lib/beat";
import { loadLanguage } from "./lib/i18n";
import { hideBrowserMenu } from "./lib/itemMenu.svelte";
import { followSight } from "./lib/sight.svelte";

const isMiniView = new URLSearchParams(window.location.search).get("view") === "mini";

async function start() {
  hideBrowserMenu();
  keepTheBeat();
  followSight();
  await loadLanguage();
  const { default: Page } = isMiniView
    ? await import("./lib/components/MiniPlayer.svelte")
    : await import("./App.svelte");
  mount(Page, { target: document.getElementById("app")! });
}

void start();
