import { $ } from "../core/utils.js";
import { state } from "../core/state.js";
import { advance, showSlide, toggleBlank } from "../sorter/fg-slides.js";
import { importFile } from "../sorter/fg-slides-import.js";
import { closeMenus } from "./menu.js";
import { openBible } from "../bible/bible.js";
import { initLooks } from "./looks.js";

export function initToolbar() {
  $("tb-bible").addEventListener("click", openBible);
  $("tb-blank").addEventListener("click", toggleBlank);
  initLooks();
}

export function initShortcuts() {
  window.addEventListener("keydown", (e) => {
    if (document.querySelector(".ed-root")) return;
    if (e.key === "Escape") closeMenus();
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") {
      e.preventDefault();
      importFile();
      return;
    }
    if (e.defaultPrevented) return;
    if (e.target?.closest?.("input, select, button, textarea")) return;
    if (state.slides.length === 0) return;

    if (e.key === "ArrowDown" || e.key === "ArrowRight" || e.key === " ") {
      e.preventDefault();
      advance();
    } else if (e.key === "ArrowUp" || e.key === "ArrowLeft") {
      e.preventDefault();
      advance();
    } else if (e.key === "b" || e.key === "B") {
      toggleBlank();
    }
  });
}
