import {
  onBackgroundChange,
  setBackgroundVisible,
  isBackgroundVisible,
  onBackgroundVisible,
} from "../shared/background-state.js";
import { state } from "./core/state.js";
import { listen } from "./core/tauri.js";
import { initWindowControls } from "./shell/window-controls.js";
import { initMenu } from "./shell/menu.js";
import { initToolbar, initShortcuts } from "./shell/toolbar.js";
import {
  initSorter,
  refreshThumbBackgrounds,
  renderThumb,
} from "./sorter/fg-slides.js";
import {
  initPreview,
  renderPreview,
  refreshPreviewBackground,
} from "./stage/preview.js";
import { initProperties } from "./shell/properties.js";
import {
  initLibrary,
  renderLibrary,
  lib,
  refreshGrid,
} from "./library/fg-lib.js";
import { initBackgroundPanel, syncPanel } from "./background/bg-slides.js";
import { loadGroups } from "./library/bg-lib-store.js";
import { initExplorer } from "./library/bg-lib.js";
import { syncCamsSoon } from "./stage/cam-usage.js";
import { on } from "./core/bus.js";
import { broadcastMessage } from "./stage/message-state.js";
import { initMessagePanel } from "./stage/message-panel.js";
import { initResizer } from "./ui/resizer.js";
import { initSliders, fillAll } from "./ui/sliders.js";
import { initTransitionUi } from "./stage/transition-ui.js";
import { setTransition } from "../shared/transition-state.js";
import "./songs/songs.js";
import "./songs/song-import.js";
import { loadOutput, saveOutput } from "../shared/output-state.js";
import { emitPayload, toPayload } from "./stage/audience.js";
import { openLaunchFile, initSessionTracking } from "./core/file-session.js";
import { initNativeBridge } from "./stage/native-bridge.js";
import { initScreens, mountScreensQuick } from "./stage/screens-config.js";
import { initStageBridge } from "./stage/stage-bridge.js";
import { initClearGroup } from "./sorter/clear-group.js";
import { initSettingsTabs } from "./shell/settings.js";
import { initProps } from "./stage/props.js";
import { initRemote } from "./stage/remote.js";
import "./songs/lyrics-fill-ui.js";
import { installColorPicker } from "./ui/color-picker.js";
import { initContextMenu } from "./ui/context-menu.js";

const applyOutputRatio = () => {
  const o = loadOutput();
  const r = Math.min(Math.max(o.w / o.h, 1), 2.4);
  document.documentElement.style.setProperty("--out-ar", String(r));
};

initWindowControls();
initSliders();
initMenu();
initToolbar();
initShortcuts();
await initNativeBridge();
initSorter();
initPreview();
initProperties();
await lib.load();
initLibrary();
initMessagePanel();
initClearGroup();
initResizer();
initTransitionUi();
initSettingsTabs();
applyOutputRatio();
installColorPicker();
initContextMenu();

await onBackgroundChange((bg) => {
  state.bg = bg;
  refreshPreviewBackground();
  syncPanel(bg);
  syncCamsSoon();
});

await onBackgroundVisible(() => {
  refreshPreviewBackground();
  syncPanel(state.bg);
});

await loadGroups();

initExplorer();
initBackgroundPanel();

listen("audience-ready", () => {
  saveOutput(loadOutput());
  setTransition({});
  setBackgroundVisible(isBackgroundVisible());
  broadcastMessage();
});

listen("output-changed", () => {
  applyOutputRatio();
  state.slides.forEach((_, i) => renderThumb(i));
  const i = state.liveIndex;
  if (i >= 0 && !state.blanked && state.slides[i])
    emitPayload(toPayload(state.slides[i]));
});

syncPanel(state.bg);
refreshThumbBackgrounds();
renderLibrary();
refreshGrid();
renderPreview();
fillAll();
on("groups-changed", syncCamsSoon);
on("lib-changed", syncCamsSoon);

await initScreens();
mountScreensQuick(document.getElementById("tb-screens"));
await initStageBridge();
await initProps();
await initSessionTracking();
await openLaunchFile();
await initRemote();
