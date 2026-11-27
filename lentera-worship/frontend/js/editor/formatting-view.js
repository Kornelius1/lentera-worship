import { el } from "./dom.js";

export const ALPHA_OPTS = [
  ["", "Normal video (no alpha)"],
  ["0", "Straight"],
  ["1", "Premultiplied"],
  ["2", "No alpha"],
  ["3", "Alpha matte"],
];

export function buildView() {
  const v = {};
  v.overlay = el("div", "cf-overlay");
  v.box = el("div", "cf-box fmt-box");
  v.sel = el("select", "fmt-sel");
  for (const [val, name] of ALPHA_OPTS) {
    const o = el("option", null, name);
    o.value = val;
    v.sel.appendChild(o);
  }
  const row = el("label", "fmt-row");
  row.append(el("span", "fmt-lbl", "Transparency"), v.sel);
  v.sum = el("div", "cf-msg fmt-sum");
  v.play = el("button", "cf-btn", "Test Alpha Player");
  v.close = el("button", "cf-btn", "Close");
  v.ok = el("button", "cf-btn", "OK");
  const foot = el("div", "fmt-foot");
  foot.append(v.sum, v.play, v.close, v.ok);
  v.box.append(el("div", "cf-title", "Formatting"), row, foot);
  v.overlay.appendChild(v.box);
  return v;
}