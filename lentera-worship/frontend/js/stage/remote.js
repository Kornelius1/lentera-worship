import { state } from "../core/state.js";
import { listen, invoke } from "../core/tauri.js";
import { on } from "../core/bus.js";
import { showSlide, toggleBlank } from "../sorter/fg-slides.js";
import {
  isBackgroundVisible,
  setBackgroundVisible,
  onBackgroundVisible,
  onBackgroundChange,
  getBackground,
  setBackground,
} from "../../shared/background-state.js";
import { toBg } from "../background/bg-slides-shared.js";
import * as G from "../library/bg-lib-store.js";
import { propsList, toggleProp, clearProps, onPropsChange } from "./props.js";
import {
  quickMessages,
  showQuick,
  onQuickChange,
  showWithPanelStyle,
} from "./message-panel.js";
import * as Msg from "./message-state.js";

const CFG_KEY = "lw-remote-msg";
const MAX_PENDING = 5;
const APPROVED_AUTO_HIDE = 30;

function loadCfg() {
  try {
    const v = JSON.parse(localStorage.getItem(CFG_KEY));
    return { preset: true, free: !!v?.free };
  } catch {
    return { preset: true, free: false };
  }
}

let msgCfg = loadCfg();
let msgOn = false;
let timer;
let lastJson = "";
let box = null;
const pending = [];

export const getRemoteMsgCfg = () => ({ ...msgCfg });

export function setRemoteMsgCfg(cfg) {
  msgCfg = { preset: true, free: !!cfg.free };
  try {
    localStorage.setItem(CFG_KEY, JSON.stringify(msgCfg));
  } catch {}
  invoke("remote_web_messages", msgCfg).catch(() => {});
  if (!msgCfg.free) {
    pending.length = 0;
    renderPending();
  }
  pushState();
}

const baseName = (p) => String(p).split(/[\\/]/).pop() || "";
const labelOf = (it) =>
  it.name || it.label || it.input?.name || (it.src ? baseName(it.src) : "");
const bgItems = () => G.selectedGroup()?.items ?? [];
const isLiveBg = (it) => {
  if (!isBackgroundVisible()) return false;
  const cur = getBackground();
  return !!cur && cur.kind === it.kind && cur.src === it.src;
};
const inRange = (v, n) => Number.isInteger(v) && v >= 0 && v < n;
const quiet = (p) => Promise.resolve(p).catch(() => {});

const showBg = (i) => {
  const it = bgItems()[i];
  if (!it) return;
  setBackgroundVisible(true);
  quiet(setBackground(toBg(it)));
};

const stepBg = (dir) => {
  const items = bgItems();
  if (!items.length) return;
  const cur = getBackground();
  const i = items.findIndex(
    (it) => it.kind === cur?.kind && it.src === cur?.src,
  );
  const next =
    i < 0
      ? dir > 0
        ? 0
        : items.length - 1
      : (i + dir + items.length) % items.length;
  showBg(next);
};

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
      bgs: bgItems().map((it) => ({ label: labelOf(it), on: isLiveBg(it) })),
      props: propsList(),
      quick: quickMessages(),
      msg: { ...msgCfg, on: msgOn },
    });
    if (json === lastJson) return;
    lastJson = json;
    invoke("remote_web_state", { json }).catch(() => {});
  }, 30);
}

function approve(p) {
  quiet(showWithPanelStyle(p.text));
  drop(p);
}

function drop(p) {
  const i = pending.indexOf(p);
  if (i >= 0) pending.splice(i, 1);
  renderPending();
}

function renderPending() {
  if (!pending.length) {
    box?.remove();
    box = null;
    return;
  }
  if (!box) {
    box = document.createElement("div");
    box.className = "rm-box";
    document.body.append(box);
  }
  const head = document.createElement("div");
  head.className = "rm-head";
  head.textContent = "Messages from remote";
  const rows = pending.map((p) => {
    const row = document.createElement("div");
    row.className = "rm-item";
    const text = document.createElement("p");
    text.textContent = p.text;
    const ok = document.createElement("button");
    ok.type = "button";
    ok.className = "rm-ok";
    ok.textContent = "Approve";
    ok.onclick = () => approve(p);
    const no = document.createElement("button");
    no.type = "button";
    no.textContent = "Reject";
    no.onclick = () => drop(p);
    row.append(text, ok, no);
    return row;
  });
  box.replaceChildren(head, ...rows);
}

export async function initRemote() {
  invoke("remote_web_messages", msgCfg).catch(() => {});

  await listen("remote-message-request", (e) => {
    if (!msgCfg.free || pending.length >= MAX_PENDING) return;
    const { id, text } = e.payload || {};
    if (typeof text !== "string" || !text.trim()) return;
    pending.push({ id, text });
    renderPending();
  });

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
    if (action === "clear-background") {
      setBackgroundVisible(false);
      return;
    }
    if (action === "clear-foreground") {
      if (!state.blanked) toggleBlank();
      return;
    }
    if (action === "clear-props" || action === "prop_clear") {
      quiet(clearProps());
      return;
    }
    if (action === "clear-message" || action === "msg_hide") {
      quiet(Msg.hideMessage());
      return;
    }

    if (action === "bg") {
      const it = bgItems()[value];
      if (it) quiet(setBackground(toBg(it)));
      return;
    }
    if (action === "goto-background") return showBg(value - 1);
    if (action === "background-next") return stepBg(1);
    if (action === "background-prev") return stepBg(-1);

    if (action === "prop") {
      if (inRange(value, propsList().length)) quiet(toggleProp(value));
      return;
    }

    if (action === "msg_preset") {
      if (msgCfg.preset && inRange(value, quickMessages().length))
        quiet(showQuick(value));
      return;
    }

    if (action === "goto-slide-number") {
      if (inRange(value - 1, state.slides.length)) showSlide(value - 1);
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
  onPropsChange(pushState);
  onQuickChange(pushState);
  Msg.onMessageChange((m) => {
    msgOn = !!m.visible;
    pushState();
  });
  await onBackgroundVisible(pushState);
  await onBackgroundChange(pushState);
  setInterval(pushState, 3000);
  pushState();
}
