import { mount } from "svelte";
import "./app.css";

const target = document.getElementById("app");

if (target) {
  const params = new URLSearchParams(window.location.search);
  if (params.get("renderDemo") === "1") {
    void import("./demo/DemoScene.svelte").then(({ default: DemoScene }) => {
      mount(DemoScene, { target });
    });
  } else {
    void import("./App.svelte").then(({ default: App }) => {
      mount(App, { target });
    });
  }
}
