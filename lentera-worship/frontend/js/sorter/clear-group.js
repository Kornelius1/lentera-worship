import { state } from "../core/state.js";
import { toggleBlank } from "./fg-slides.js";
import {
  setBackgroundVisible,
  isBackgroundVisible,
  onBackgroundVisible,
} from "../../shared/background-state.js";
import * as Msg from "../stage/message-state.js";
import { setStatus } from "../core/utils.js";
import {
  activeProps,
  clearProps,
  restoreProps,
  toggleClearProps,
  onPropsChange,
} from "../stage/props.js";

let lastMsg = null;
let snapshot = null;
let busy = false;

const slideCleared = () => !!state.blanked;
const bgCleared = () => !isBackgroundVisible();
const msgCleared = () => !lastMsg || !lastMsg.visible;
const propsCleared = () => activeProps().length === 0;

const bgAvailable = () => !document.getElementById("bg-toggle")?.disabled;

function syncButtons() {
  const all = document.getElementById("tb-clear-all");
  if (all) {
    const every =
      slideCleared() &&
      (bgCleared() || !bgAvailable()) &&
      msgCleared() &&
      propsCleared();
    all.setAttribute("aria-pressed", String(every));
  }
}

function forget() {
  if (!busy) snapshot = null;
}

async function clearSlide(on) {
  if (slideCleared() === on) return;
  toggleBlank();
}

async function clearBg(on) {
  if (!bgAvailable()) return;
  if (bgCleared() === on) return;
  await setBackgroundVisible(!on);
}

async function clearMsg(on) {
  if (on) {
    if (!msgCleared()) await Msg.hideMessage();
    return;
  }
  if (lastMsg && !lastMsg.visible) {
    const { visible, ...cfg } = lastMsg;
    await Msg.showMessage(cfg, 0);
  }
}

export async function clearAll() {
  busy = true;
  try {
    if (snapshot) {
      const s = snapshot;
      snapshot = null;
      if (s.slide) await clearSlide(false);
      if (s.bg) await clearBg(false);
      if (s.msg) await clearMsg(false);
      if (s.props.length) await restoreProps(s.props);
      setStatus("Layers restored.");
    } else {
      const s = {
        slide: !slideCleared(),
        bg: bgAvailable() && !bgCleared(),
        msg: !msgCleared(),
        props: activeProps(),
      };
      if (!s.slide && !s.bg && !s.msg && !s.props.length) return;
      snapshot = s;
      if (s.slide) await clearSlide(true);
      if (s.bg) await clearBg(true);
      if (s.msg) await clearMsg(true);
      if (s.props.length) await clearProps();
      setStatus("All layers cleared. Press F1 again to restore.");
    }
  } catch (err) {
    console.error("clearAll:", err);
    snapshot = null;
  } finally {
    busy = false;
    syncButtons();
  }
}

function typing(e) {
  const t = e.target;
  if (!t || !t.tagName) return false;
  if (t.isContentEditable) return true;
  const tag = t.tagName;
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag === "INPUT") {
    const type = (t.type || "text").toLowerCase();
    return !["button", "checkbox", "radio", "range", "color"].includes(type);
  }
  return false;
}

export function initClearGroup() {
  Msg.onMessageChange((m) => {
    if (m && m.text) lastMsg = { ...m };
    else if (m) lastMsg = lastMsg ? { ...lastMsg, visible: !!m.visible } : null;
    forget();
    syncButtons();
  });
  onBackgroundVisible(() => {
    forget();
    syncButtons();
  });
  onPropsChange(() => {
    forget();
    syncButtons();
  });
  document.addEventListener("click", (e) => {
    if (e.target.closest?.("#tb-blank")) {
      forget();
      setTimeout(syncButtons, 0);
    }
  });

  const keys = {
    F1: () => clearAll(),
    F2: () => {
      forget();
      toggleBlank();
      setTimeout(syncButtons, 0);
    },
    F3: () => {
      forget();
      if (bgAvailable()) setBackgroundVisible(bgCleared());
    },
    F4: () => {
      forget();
      clearMsg(!msgCleared());
    },
    F5: () => {
      forget();
      toggleClearProps();
    },
  };

  document.addEventListener("keydown", (e) => {
    const fn = keys[e.key];
    if (!fn || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
    if (typing(e)) return;
    e.preventDefault();
    fn();
  });

  document
    .getElementById("tb-clear-all")
    ?.addEventListener("click", () => clearAll());

  syncButtons();
}
