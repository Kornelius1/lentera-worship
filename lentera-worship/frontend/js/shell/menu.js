import { $, setStatus } from "../core/utils.js";
import { state } from "../core/state.js";
import { refreshThumbBackgrounds } from "../sorter/fg-slides.js";
import { importFile } from "../sorter/fg-slides-import.js";
import { resetConfirmations } from "../ui/confirm.js";
import { openAbout } from "./about.js";
import { openSettings } from "./settings.js";
import { resetSizes, togglePanel, isPanelHidden } from "../ui/resizer.js";
import { openLibraryFind, deleteActiveSlide } from "../library/fg-lib.js";
import {
  newWindow,
  saveSession,
  saveSessionAs,
  exportSession,
  importSession,
  openSessionPath,
  getRecent,
  clearRecent,
  baseName,
  autosaveOn,
  setAutosave,
} from "../core/file-session.js";
import { openLooks, getLooks, getLiveLook, goLive } from "./looks.js";
import { nativeIdentify } from "../stage/native-bridge.js";

const win = window.__TAURI__.window.getCurrentWindow();

const REPO = "https://github.com/Kornelius1/lentera-worship";

function openScreens() {
  openSettings();
  window.dispatchEvent(
    new CustomEvent("lw-settings-tab", { detail: "screens" }),
  );
}

const openUrl = (url) => async () => {
  try {
    await window.__TAURI__.opener.openUrl(url);
  } catch (err) {
    console.error("openUrl gagal:", err);
    setStatus("Couldn't open the link.");
  }
};

// Theme
const THEME_KEY = "pc.theme";
function setTheme(t) {
  document.documentElement.dataset.theme = t;
  try {
    localStorage.setItem(THEME_KEY, t);
  } catch {}
}
try {
  setTheme(localStorage.getItem(THEME_KEY) || "dark");
} catch {}

const toggleHidden = (id) => () => {
  $(id).hidden = !$(id).hidden;
};
const visible = (id) => () => !$(id).hidden;
const pressed = (id) => () => $(id).getAttribute("aria-pressed") === "true";
const press = (id) => () => $(id).click(); // reuse the existing button, so logic isn't duplicated

function resetLayout() {
  $("toolbar").hidden = false;
  resetSizes();
  viewBtn("view-menu", "small")?.click();
  viewBtn("bg-view-menu", "small")?.click();
  setStatus("Layout reset.");
}

const VIEWS = [
  { id: "xl", label: "Extra large icons" },
  { id: "large", label: "Large icons" },
  { id: "medium", label: "Medium icons" },
  { id: "small", label: "Small icons" },
  { sep: true },
  { id: "list", label: "List" },
  { id: "tiles", label: "Tiles" },
];

const viewBtn = (menuId, id) => $(menuId)?.querySelector(`[data-view="${id}"]`);

const viewSubmenu = (menuId) =>
  VIEWS.map((v) =>
    v.sep
      ? v
      : {
          label: v.label,
          checked: () =>
            viewBtn(menuId, v.id)?.getAttribute("aria-checked") === "true",
          run: () => viewBtn(menuId, v.id)?.click(),
        },
  );

const MENUS = [
  {
    label: "File",
    get items() {
      const recent = getRecent();
      return [
        { label: "New window", key: "Ctrl+N", run: () => newWindow() },
        { label: "Open session…", key: "Ctrl+O", run: () => importSession() },
        {
          label: "Open recent",
          disabled: !recent.length,
          submenu: [
            ...recent.map((p) => ({
              label: baseName(p),
              title: p, // path lengkap muncul saat hover
              run: () => openSessionPath(p),
            })),
            { sep: true },
            { label: "Clear recent", run: () => clearRecent() },
          ],
        },
        { label: "Save session", key: "Ctrl+S", run: () => saveSession() },
        {
          label: "Save session as…",
          key: "Ctrl+Shift+S",
          run: () => saveSessionAs(),
        },
        { label: "Export session…", run: () => exportSession() },
        { sep: true },
        { label: "Import file…", run: () => importFile() },
        { sep: true },
        { label: "New group", run: press("lib-new") },
        { label: "Add files to group…", run: press("lib-add") },
        { sep: true },
        { label: "Add song…", run: press("lib-song") },
        { label: "Import songs…", run: press("lib-import-song") },
        { sep: true },
        {
          label: "Autosave",
          checked: () => autosaveOn(),
          run: () => setAutosave(!autosaveOn()),
        },
        { sep: true },
        { label: "Exit", key: "Ctrl+Q", run: () => win.close() },
      ];
    },
  },
  {
    label: "Edit",
    items: [
      { label: "Edit slide…", key: "Enter", run: press("tb-edit") },
      { label: "Delete slide", key: "Del", run: () => deleteActiveSlide() },
      { label: "Find…", key: "Ctrl+F", run: () => openLibraryFind() },
    ],
  },
  {
    label: "View",
    items: [
      {
        label: "Foreground Library",
        checked: () => !isPanelHidden("library"),
        run: () => togglePanel("library"),
      },
      {
        label: "Slide Foreground",
        checked: () => !isPanelHidden("sorter"),
        run: () => togglePanel("sorter"),
      },
      {
        label: "Properties",
        checked: () => !isPanelHidden("props"),
        run: () => togglePanel("props"),
      },
      { sep: true },
      {
        label: "Background Library",
        checked: () => !isPanelHidden("bg-explorer"),
        run: () => togglePanel("bg-explorer"),
      },
      {
        label: "Slide Background",
        checked: () => !isPanelHidden("bg-detail"),
        run: () => togglePanel("bg-detail"),
      },
      {
        label: "Message",
        checked: () => !isPanelHidden("msg-panel"),
        run: () => togglePanel("msg-panel"),
      },
      { sep: true },
      {
        label: "Bible & Transitions Bar",
        checked: visible("toolbar"),
        run: toggleHidden("toolbar"),
      },
      { sep: true },
      {
        label: "Background in thumbnails",
        checked: () => state.showBgInThumbs,
        run: () => {
          state.showBgInThumbs = !state.showBgInThumbs;
          refreshThumbBackgrounds();
        },
      },
      { sep: true },
      {
        label: "Fullscreen",
        key: "F11",
        run: () =>
          window.dispatchEvent(new KeyboardEvent("keydown", { key: "F11" })),
      },
      { sep: true },
      { label: "Foreground view", submenu: viewSubmenu("view-menu") },
      { label: "Background view", submenu: viewSubmenu("bg-view-menu") },
      { sep: true },
      { label: "Reset layout", run: resetLayout },
    ],
  },
  {
    label: "Output",
    items: [
      {
        label: "Audience window",
        checked: pressed("tb-audience"),
        run: press("tb-audience"),
      },
      {
        label: "Clear all",
        key: "F1",
        checked: pressed("tb-clear-all"),
        run: press("tb-clear-all"),
      },
      {
        label: "Clear slide",
        key: "F2",
        checked: pressed("tb-blank"),
        run: press("tb-blank"),
      },
      {
        label: "Clear background",
        key: "F3",
        checked: pressed("bg-toggle"),
        run: press("bg-toggle"),
      },
      {
        label: "Clear props",
        key: "F5",
        run: () =>
          window.dispatchEvent(new KeyboardEvent("keydown", { key: "F5" })),
      },
      {
        label: "Props…",
        run: () => window.dispatchEvent(new CustomEvent("lw-open-props")),
      },
      { sep: true },
      { label: "Bible…", run: press("tb-bible") },
    ],
  },
  {
    label: "Screens",
    get items() {
      return [
        { label: "Configure Screens…", key: "Ctrl+Alt+1", run: openScreens },
        { label: "Edit Looks…", key: "Ctrl+Alt+2", run: () => openLooks() },
        { sep: true },
        {
          label: `Live: ${getLiveLook() || "none"}`,
          submenu: getLooks().map((look) => ({
            label: look.name,
            checked: () => look.name === getLiveLook(),
            run: () =>
              goLive(look).catch((e) => setStatus(`Look failed: ${e}`)),
          })),
        },
        { sep: true },
        {
          label: "Audience window",
          checked: pressed("tb-audience"),
          run: press("tb-audience"),
        },
        { label: "Identify Screens", run: () => nativeIdentify() },
      ];
    },
  },
  {
    label: "Tools",
    items: [
      { label: "Settings…", key: "Ctrl+,", run: () => openSettings() },
      {
        label: "Reset confirmation dialogs",
        run: () => {
          resetConfirmations();
          setStatus("Confirmations enabled again.");
        },
      },
    ],
  },
  {
    label: "Help",
    items: [
      { label: "Check for updates", run: openUrl(REPO + "/releases/latest") },
      { label: "User guide", run: openUrl(REPO + "#readme") },
      { label: "Report an issue", run: openUrl(REPO + "/issues/new") },
      { sep: true },
      {
        label: "Support this project",
        run: openUrl("https://saweria.co/lenteraworship"),
      },
      { label: "About Lentera Worship", run: () => openAbout() },
    ],
  },
];

const wraps = [];
let openMenu = -1;

function fillItems(parent, items) {
  for (const it of items) {
    if (it.sep) {
      const s = document.createElement("div");
      s.className = "dd-sep";
      parent.appendChild(s);
      continue;
    }

    const b = document.createElement("button");
    b.className = "dd-item";
    b.disabled = !!it.disabled;
    if (it.title) b.title = it.title;

    const chk = document.createElement("span");
    chk.className = "chk";
    chk.textContent = it.checked && it.checked() ? "●" : "";
    const lab = document.createElement("span");
    lab.textContent = it.label;
    const key = document.createElement("span");
    key.className = "dd-key";
    if (it.submenu) key.classList.add("dd-arrow");
    else key.textContent = it.key || "";
    b.append(chk, lab, key);

    if (it.submenu && !it.disabled) {
      const wrap = document.createElement("div");
      wrap.className = "dd-sub";
      const sub = document.createElement("div");
      sub.className = "dd-submenu";
      fillItems(sub, it.submenu);
      // klik pada induk submenu tidak menutup menu
      b.addEventListener("click", (e) => e.stopPropagation());
      wrap.append(b, sub);
      parent.appendChild(wrap);
    } else {
      b.addEventListener("click", () => {
        closeMenus();
        if (it.run) it.run();
      });
      parent.appendChild(b);
    }
  }
}

function fillDropdown(dd, menu) {
  dd.replaceChildren();
  fillItems(dd, menu.items);
}

function setOpen(mi) {
  openMenu = mi;
  wraps.forEach((w, i) => {
    w.classList.toggle("open", i === mi);
    if (i === mi) fillDropdown(w.querySelector(".dropdown"), MENUS[i]);
  });
}
export const closeMenus = () => setOpen(-1);

export function initMenu() {
  const bar = $("menubar");
  MENUS.forEach((m, mi) => {
    const wrap = document.createElement("div");
    wrap.className = "menu";
    const btn = document.createElement("button");
    btn.className = "menu-btn";
    btn.textContent = m.label;
    const dd = document.createElement("div");
    dd.className = "dropdown";
    wrap.append(btn, dd);
    bar.appendChild(wrap);
    wraps.push(wrap);
    btn.addEventListener("click", () => setOpen(openMenu === mi ? -1 : mi));
    btn.addEventListener("mouseenter", () => {
      if (openMenu >= 0) setOpen(mi);
    });
  });
  document.addEventListener("mousedown", (e) => {
    if (!e.target.closest(".menu")) closeMenus();
  });
  document.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    if (document.querySelector("dialog[open]")) return;
    if (e.altKey && e.code === "Digit1") {
      e.preventDefault();
      openScreens();
      return;
    }
    const k = e.key.toLowerCase();
    if (k === "s") {
      e.preventDefault();
      e.shiftKey ? saveSessionAs() : saveSession();
    } else if (k === "n") {
      e.preventDefault();
      newWindow();
    } else if (k === "o") {
      e.preventDefault();
      importSession();
    } else if (k === ",") {
      e.preventDefault();
      openSettings();
    }
  });
}
