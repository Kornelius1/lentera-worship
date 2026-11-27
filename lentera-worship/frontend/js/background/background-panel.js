// Panel background: pintu masuk. Bagian lain ada di js/background/*
import { on } from "../core/bus.js";
import { $ } from "../core/utils.js";
import {
  clearBackground,
  setBackgroundVisible,
  isBackgroundVisible,
} from "../../shared/background-state.js";
import * as G from "../library/groups.js";
import { ps } from "./bg-shared.js";
import {
  applyTile,
  refreshArea,
  syncEye,
  syncSettings,
  initBgZoom,
} from "./bg-view.js";
import { previewTile, air } from "./bg-actions.js";
import { initDropzone } from "./bg-dropzone.js";
import { initBgKeys } from "./bg-keys.js";
import { initBgMenu } from "./bg-menu.js";
import { initGridNav } from "../ui/grid-nav.js";

// Kompatibilitas: library.js dan background-state.js masih mengimpor dari file ini.
export { pick } from "./bg-actions.js";
export { syncPanel } from "./bg-view.js";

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
    preview: (i) => previewTile(items()[i]),
    air: (i) => air(items()[i]),
  });

  initBgKeys();
  initDropzone();

  // pengaturan
  const eye = $("bg-toggle");
  eye.addEventListener("click", async () => {
    if (!ps.cur) return;
    await setBackgroundVisible(!isBackgroundVisible());
    syncEye();
  });
  eye.addEventListener("contextmenu", async (e) => {
    // right-click: remove the selection
    e.preventDefault();
    await clearBackground();
    syncEye();
  });

  initBgMenu();
  initBgZoom();
  refresh();
}
