// Panel background: pintu masuk. Bagian lain ada di js/background/*
import { on } from "../core/bus.js";
import { $ } from "../core/utils.js";
import {
  clearBackground,
  setBackgroundVisible,
  isBackgroundVisible,
  onBackgroundVisible,
} from "../../shared/background-state.js";
import * as G from "../library/bg-lib-store.js";
import { ps } from "./bg-slides-shared.js";
import { air } from "./bg-slides-actions.js";
import { initDropzone } from "./bg-slides-dropzone.js";
import { initBgKeys } from "./bg-slides-keys.js";
import { initBgMenu } from "./bg-slides-menu.js";
import { initGridNav } from "../ui/grid-nav.js";
import {
  applyTile,
  refreshArea,
  syncEye,
  syncSettings,
} from "./bg-slides-tiles.js";
import { initViewMenu } from "../ui/view-menu.js";

export { pick } from "./bg-slides-actions.js";
export { syncPanel } from "./bg-slides-tiles.js";

// ---------- init (panggil SETELAH loadGroups) ----------
export function initBackgroundPanel() {
  const refresh = () => {
    refreshArea();
    syncSettings();
  };
  on("groups-changed", refresh);
  on("selection-changed", refresh);
  on("item-updated", (it) => applyTile(it));

  const items = () => G.selectedGroup()?.items || [];

  initGridNav($("bg-slides"), {
    sel: ".bgt",
    cur: () => items().findIndex((i) => i.id === ps.tileSel),
    preview: (i) => air(items()[i]),
    air: (i) => air(items()[i]),
  });

  initBgKeys();
  initDropzone();

  // pengaturan
  const eye = $("bg-toggle");
  eye.addEventListener("click", async () => {
    if (!ps.cur) return;
    await setBackgroundVisible(!isBackgroundVisible());
  });
  eye.addEventListener("contextmenu", async (e) => {
    e.preventDefault();
    await clearBackground();
    syncEye();
  });
  onBackgroundVisible(() => {
    syncEye();
    refreshArea();
  });

  initBgMenu();
  initViewMenu({
    btn: $("bg-view-btn"),
    menu: $("bg-view-menu"),
    grid: $("bg-grid"),
    key: "view.bg",
    cssVar: "--bgt",
    sizes: { xl: 300, large: 220, medium: 160, small: 100 },
  });
  refresh();
}
