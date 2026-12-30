import "./tokens.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { sayLanguage } from "./lib/lyricLanguage";

const target = document.getElementById("app");
if (!target) {
  throw new Error("missing #app in index.html");
}

sayLanguage(document.documentElement);

export default mount(App, { target });
