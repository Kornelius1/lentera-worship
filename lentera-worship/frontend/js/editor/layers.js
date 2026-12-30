import { el } from "./dom.js";
import { layerLabel } from "./fields.js";
import { ed, L, q, onEd, fireEd } from "./session.js";
import { addText } from "./shortcuts.js";
import { markCurrent } from "./filmstrip.js";

export function renderLayers() {
  const box = q(".ed-list");
  box.replaceChildren();

  const bar = el("div", "ed-laybar");
  const add = el("button", "ed-btn", "+ Text");
  add.type = "button";
  add.addEventListener("click", addText);
  const all = el("button", "ed-btn", "Select all");
  all.type = "button";
  all.title = "Select every layer in this group";
  all.addEventListener("click", () => {
    ed.slides.clear();
    markCurrent();
    ed.items.forEach((it) => it.layers.forEach((l) => ed.multi.add(l)));
    fireEd("multi");
  });
  bar.append(add, all);
  box.appendChild(bar);

  if (!L().length) {
    box.appendChild(el("p", "ed-empty", "Slide ini belum punya layer."));
    return;
  }
  L().forEach((l, i) => {
    const multi = ed.multi.size > 1 && ed.multi.has(l);
    const row = el(
      "button",
      "ed-layer" + (i === ed.sel ? " sel" : "") + (multi ? " multi" : ""),
      layerLabel(l, i),
    );
    row.type = "button";
    row.addEventListener("click", (e) => {
      const cur = L()[ed.sel];
      if (e.ctrlKey || e.metaKey) {
        if (!ed.multi.size && cur) ed.multi.add(cur);
        if (ed.multi.has(l)) ed.multi.delete(l);
        else ed.multi.add(l);
        fireEd("multi");
      } else if (e.shiftKey && ed.sel >= 0) {
        const a = Math.min(ed.sel, i);
        const b = Math.max(ed.sel, i);
        ed.multi.clear();
        L()
          .slice(a, b + 1)
          .forEach((x) => ed.multi.add(x));
        fireEd("multi");
      } else {
        fireEd("layer:request", i);
      }
    });
    box.appendChild(row);
  });
}

onEd("multi", () => ed.root && renderLayers());
