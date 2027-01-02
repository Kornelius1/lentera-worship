import { el } from "./dom.js";
import { ed, L, q } from "./session.js";
import { push } from "./history.js";

const field = (label, input) => {
  const row = el("label", "ed-f");
  row.append(el("span", "ed-fl", label), input);
  return row;
};

export function renderBuild() {
  const box = q(".ed-build");
  const l = L()[ed.sel];
  box.replaceChildren();
  if (!l) return;

  const effect = el("select");
  for (const [value, name] of [["", "None"], ["fade", "Fade"], ["up", "Rise"]]) {
    const o = el("option", null, name);
    o.value = value;
    effect.appendChild(o);
  }
  effect.value = l.build_in?.effect || "";

  const delay = el("input");
  delay.type = "number";
  delay.min = "0";
  delay.max = "10";
  delay.step = "0.5";
  delay.value = String((l.build_in?.delay || 0) / 1000);

  const click = el("input");
  click.type = "checkbox";
  click.checked = !!l.build_in?.click;

  const apply = () => {
    const seconds = Math.min(10, Math.max(0, Number(delay.value) || 0));
    l.build_in = effect.value
      ? { effect: effect.value, delay: Math.round(seconds * 1000), click: click.checked }
      : null;
    push();
    renderBuild();
  };
  for (const input of [effect, delay, click]) input.addEventListener("change", apply);

  box.append(field("Build In", effect), field("Delay (s)", delay), field("On click", click));
}

export function initBuildTabs() {
  const tabs = [...ed.root.querySelectorAll("[data-pane]")];
  for (const tab of tabs) {
    tab.addEventListener("click", () => {
      for (const t of tabs) t.setAttribute("aria-pressed", String(t === tab));
      q(".ed-fields").hidden = tab.dataset.pane !== "fields";
      q(".ed-build").hidden = tab.dataset.pane !== "build";
    });
  }
}