// Filmstrip kiri: thumbnail semua slide dalam grup yang sedang diedit.
import { state } from "../core/state.js";
import { el } from "./dom.js";
import { ed, q, onEd, fireEd } from "./session.js";
import { payloadFor } from "./canvas.js";

const SR = window.SlideRenderer;

let thumbs = [];
const pending = new Set();
let timer = 0;

export function renderFsThumb(k) {
  const th = thumbs[k];
  if (!ed.root || !th) return;
  SR.renderThumbnail(th, payloadFor(k));
  if (th._bg)
    SR.renderBackground(th._bg, state.showBgInThumbs ? state.bg : null, {
      preview: true,
    });
}
export const renderAllThumbs = () => thumbs.forEach((_, k) => renderFsThumb(k));

// render ulang thumbnail ditunda 120 ms supaya mengetik tidak berat
export function queueThumb(k) {
  pending.add(k);
  clearTimeout(timer);
  timer = setTimeout(() => {
    pending.forEach(renderFsThumb);
    pending.clear();
  }, 120);
}

export function buildFilmstrip() {
  const fs = q(".ed-fs");
  fs.replaceChildren();
  thumbs = [];
  ed.items.forEach((it, k) => {
    const s = state.slides[it.index];
    const b = el("button", "ed-fs-i" + (k === ed.cur ? " sel" : ""));
    b.type = "button";
    b.dataset.k = k;
    const th = el("div", "thumb ed-fs-th");
    const cap = el("div", "ed-fs-cap");
    cap.append(
      el("span", "ed-fs-n", String(it.index + 1)),
      el("span", "ed-fs-t", s.label || ""),
    );
    b.append(th, cap);
    fs.appendChild(b);
    thumbs[k] = th;
    renderFsThumb(k);
  });
  fs.onclick = (e) => {
    const b = e.target.closest(".ed-fs-i");
    if (!b) {
      if (ed.slides.size) {
        ed.slides.clear();
        markCurrent();
      }
      return;
    }
    const k = Number(b.dataset.k);
    if (e.ctrlKey || e.metaKey) {
      if (!ed.slides.size) ed.slides.add(ed.cur);
      if (ed.slides.has(k)) ed.slides.delete(k);
      else ed.slides.add(k);
      markCurrent();
      return;
    }
    if (e.shiftKey) {
      const a = Math.min(ed.cur, k);
      const z = Math.max(ed.cur, k);
      ed.slides.clear();
      for (let i = a; i <= z; i++) ed.slides.add(i);
      markCurrent();
      return;
    }
    ed.slides.clear();
    markCurrent();
    fireEd("slide:request", k);
  };
}

export function markCurrent() {
  q(".ed-fs")
    .querySelectorAll(".ed-fs-i")
    .forEach((b, k) => {
      b.classList.toggle("sel", k === ed.cur);
      b.classList.toggle("multi", ed.slides.size > 1 && ed.slides.has(k));
      if (k === ed.cur) b.scrollIntoView({ block: "nearest" });
    });
}

export function disposeFilmstrip() {
  clearTimeout(timer);
  pending.clear();
  thumbs = [];
}

onEd("text:changed", () => ed.root && queueThumb(ed.cur));
onEd("changed", () => ed.root && queueThumb(ed.cur));
onEd("restored", () => ed.root && renderAllThumbs());
onEd("thumbs:all", () => ed.root && renderAllThumbs());
