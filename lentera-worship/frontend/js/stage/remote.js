import { state } from "../core/state.js";
import { listen, invoke } from "../core/tauri.js";
import { on } from "../core/bus.js";
import { showSlide, toggleBlank } from "../sorter/fg-slides.js";
import {
  isBackgroundVisible,
  setBackgroundVisible,
  onBackgroundVisible,
} from "../../shared/background-state.js";

let timer;

function pushState() {
  clearTimeout(timer);
  timer = setTimeout(() => {
    const slides = state.slides.map((s, i) => ({
      n: i + 1,
      label: s.label || s.folder_name || "",
    }));
    const json = JSON.stringify({
      slides,
      active: state.activeIndex,
      live: state.liveIndex ?? -1,
      blanked: !!state.blanked,
      clear: !isBackgroundVisible(),
    });
    invoke("remote_web_state", { json }).catch(() => {});
  }, 30);
}

export async function initRemote() {
  await listen("remote-action", (e) => {
    const { action, value } = e.payload;
    if (action === "clearall") {
      document.getElementById("tb-clear-all")?.click();
      return;
    }
    if (action === "clear") {
      setBackgroundVisible(!isBackgroundVisible());
      return;
    }
    if (state.slides.length === 0) return;
    if (action === "next") showSlide(state.activeIndex + 1);
    else if (action === "prev") showSlide(state.activeIndex - 1);
    else if (action === "goto" && Number.isInteger(value)) showSlide(value);
    else if (action === "blank") toggleBlank();
  });

  on("slide:live", (i) => {
    invoke("remote_slide_changed", { index: i }).catch(() => {});
    pushState();
  });
  on("slides:loaded", pushState);
  on("slide:shown", pushState);
  on("blank:changed", pushState);
  await onBackgroundVisible(pushState);
  pushState();
}
