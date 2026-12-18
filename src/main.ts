import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import MiniPlayer from "./lib/components/MiniPlayer.svelte";

const isMiniView =
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).get("view") === "mini";

const app = mount(isMiniView ? MiniPlayer : App, {
  target: document.getElementById("app")!,
});

export default app;
