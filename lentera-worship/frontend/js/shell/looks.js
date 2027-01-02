import {
  nativeSpout,
  nativeNdiOut,
  nativeAudienceLook,
} from "../stage/native-bridge.js";

const KEY = "lw-looks";
const LIVE_KEY = "lw-looks-live";
const OUTPUTS = [
  { id: "spout", name: "Spout", store: "lw-spout", apply: nativeSpout },
  { id: "ndi", name: "NDI", store: "lw-ndi-out", apply: nativeNdiOut },
];
const ROWS = [
  ["on", "Output on"],
  [1, "Media"],
  [2, "Slide"],
  [4, "Props"],
  [8, "Messages"],
  ["lowerThird", "Lower Third theme"],
  ["instant", "No animation"],
];

const column = () => ({ on: false, bits: 6, lowerThird: true, instant: true });
const preset = (name) => ({ name, spout: column(), ndi: column() });
const projector = () => ({ bits: 15, lowerThird: false, instant: false });
const COLUMNS = [{ id: "audience", name: "Projector" }, ...OUTPUTS];
const columnOf = (look, id) =>
  (look[id] ||= id === "audience" ? projector() : column());

let dialog = null;
let data = null;
let selected = 0;

const read = (key) => {
  try {
    return JSON.parse(localStorage.getItem(key));
  } catch {
    return null;
  }
};

const save = () => localStorage.setItem(KEY, JSON.stringify(data));

const make = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};

const button = (label, action) =>
  make("button", { type: "button", textContent: label, onclick: action });

function cell(col, key) {
  const box = make("input", { type: "checkbox" });
  const bit = typeof key === "number";
  box.checked = bit ? !!(col.bits & key) : !!col[key];
  box.onchange = () => {
    if (bit) col.bits = box.checked ? col.bits | key : col.bits & ~key;
    else col[key] = box.checked;
    save();
  };
  return box;
}

async function makeLive(look) {
  await nativeAudienceLook(columnOf(look, "audience"));
  for (const output of OUTPUTS) {
    const col = look[output.id];
    const current = read(output.store) || { fps: 30, name: "Lentera Worship" };
    await output.apply({
      ...current,
      on: col.on && col.bits > 0,
      layers: col.bits > 0 ? [`look-${col.bits}`] : [],
      instant: col.instant,
      lowerThird: col.lowerThird,
    });
  }
}

export const getLooks = () => read(KEY) || [preset("Default")];

export const getLiveLook = () => localStorage.getItem(LIVE_KEY) || "";

export async function goLive(look) {
  await makeLive(look);
  localStorage.setItem(LIVE_KEY, look.name);
}

function render() {
  const look = data[selected];

  const list = make(
    "div",
    {},
    ...data.map((item, i) => {
      const b = button(item.name, () => {
        selected = i;
        render();
      });
      b.setAttribute("aria-pressed", String(i === selected));
      return b;
    }),
    button("+", () => {
      data.push({ ...structuredClone(look), name: `Look ${data.length + 1}` });
      selected = data.length - 1;
      save();
      render();
    }),
  );

  const name = make("input", { value: look.name });
  name.onchange = () => {
    look.name = name.value.trim() || look.name;
    save();
    render();
  };

  const table = make(
    "table",
    {},
    make(
      "tr",
      {},
      make("th"),
      ...COLUMNS.map((o) => make("th", { textContent: o.name })),
    ),
    ...ROWS.map(([key, label]) =>
      make(
        "tr",
        {},
        make("td", { textContent: label }),
        ...COLUMNS.map((o) =>
          make(
            "td",
            { align: "center" },
            o.id === "audience" && key === "on"
              ? "–"
              : cell(columnOf(look, o.id), key),
          ),
        ),
      ),
    ),
  );

  const status = make("span");
  const actions = make(
    "div",
    {},
    button("Make Live", async () => {
      try {
        await goLive(look);
        status.textContent = ` Live: ${look.name}`;
      } catch (e) {
        status.textContent = ` Failed: ${e}`;
      }
    }),
    button("Delete", () => {
      if (data.length === 1) return;
      data.splice(selected, 1);
      selected = 0;
      save();
      render();
    }),
    button("Close", () => dialog.close()),
    status,
  );

  dialog.replaceChildren(list, name, table, actions);
}

export function openLooks() {
  data = read(KEY) || [preset("Default")];
  selected = Math.min(selected, data.length - 1);
  if (!dialog) {
    dialog = make("dialog");
    dialog.addEventListener("keydown", (e) => e.stopPropagation());
    document.body.appendChild(dialog);
  }
  render();
  if (!dialog.open) dialog.showModal();
}

export function initLooks() {
  const live = getLooks().find((look) => look.name === getLiveLook());
  if (live) nativeAudienceLook(columnOf(live, "audience"));  
  window.addEventListener("keydown", (e) => {
    if (e.ctrlKey && e.altKey && e.code === "Digit2") {
      e.preventDefault();
      openLooks();
    }
  });
}
