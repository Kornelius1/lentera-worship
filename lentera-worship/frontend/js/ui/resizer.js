const KEY = "pc.layout.v2";
const DEF = { libW: 240, propsW: 300, bgW: 240, msgW: 300, bottomH: 220 };
const MIN = { libW: 140, propsW: 200, bgW: 140, msgW: 200, bottomH: 120 };
const SPLIT = 6;
const CENTER_MIN = 240;
const APP_MIN = 220;
const SNAP = 40;

const ROWS = [
  {
    root: "workspace",
    fallback: "library",
    panels: [
      { id: "library", key: "libW" },
      { id: "sorter", key: null },
      { id: "props", key: "propsW" },
    ],
  },
  {
    root: "media-panel",
    panels: [
      { id: "bg-explorer", key: "bgW" },
      { id: "bg-detail", key: null },
      { id: "msg-panel", key: "msgW" },
    ],
  },
];

let size = { ...DEF };
let hidden = {};

try {
  const raw = JSON.parse(localStorage.getItem(KEY));
  if (raw) {
    Object.assign(size, raw.size || {});
    hidden = raw.hidden || {};
  }
} catch {}

const save = () => {
  try {
    localStorage.setItem(KEY, JSON.stringify({ size, hidden }));
  } catch {}
};

const $ = (id) => document.getElementById(id);
const isOn = (p) => !hidden[p.id];

function makeSplit(cls) {
  const el = document.createElement("div");
  el.className = "lw-split " + cls;
  el.setAttribute("role", "separator");
  return el;
}

function rowMax(row, key) {
  const vis = row.panels.filter(isOn);
  const others = vis
    .filter((p) => p.key && p.key !== key)
    .reduce((a, p) => a + size[p.key], 0);
  const gaps = Math.max(vis.length - 1, 0) * SPLIT;
  return row.el.clientWidth - others - gaps - CENTER_MIN;
}

function bindColumn(row, sp) {
  sp.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !sp._t) return;
    e.preventDefault();
    const { key, dir } = sp._t;
    const panel = row.panels.find((q) => q.key === key);
    const startX = e.clientX;
    const base = hidden[panel.id] ? 0 : size[key];
    const collapseAt = MIN[key] * 0.45;
    const expandAt = MIN[key] * 0.6;
    sp.setPointerCapture(e.pointerId);
    sp.classList.add("drag");
    document.body.classList.add("lw-drag-h");

    const move = (ev) => {
      const next = base + (ev.clientX - startX) * dir;

      if (hidden[panel.id]) {
        if (next < expandAt) return;
        hidden[panel.id] = false;
        size[key] = Math.round(
          Math.max(MIN[key], Math.min(next, rowMax(row, key))),
        );
        applyAll();
        return;
      }

      if (next < collapseAt) {
        hidden[panel.id] = true;
        applyAll();
        return;
      }

      const clamped = Math.round(
        Math.max(MIN[key], Math.min(next, rowMax(row, key))),
      );
      if (clamped === size[key]) return;
      size[key] = clamped;
      applyRow(row);
    };

    const up = () => {
      sp.removeEventListener("pointermove", move);
      sp.removeEventListener("pointerup", up);
      sp.removeEventListener("pointercancel", up);
      sp.classList.remove("drag");
      document.body.classList.remove("lw-drag-h");
      save();
    };

    sp.addEventListener("pointermove", move);
    sp.addEventListener("pointerup", up);
    sp.addEventListener("pointercancel", up);
  });

  sp.addEventListener("dblclick", () => {
    if (!sp._t) return;
    const { key } = sp._t;
    const panel = row.panels.find((q) => q.key === key);
    hidden[panel.id] = false;
    size[key] = DEF[key];
    applyAll();
    save();
  });
}

function setupRow(row) {
  row.el = $(row.root);
  row.panels.forEach((p) => {
    p.el = $(p.id);
  });
  row.sps = [makeSplit("lw-col"), makeSplit("lw-col")];
  row.sps.forEach((sp) => {
    row.el.appendChild(sp);
    bindColumn(row, sp);
  });
}

function applyRow(row) {
  const [L, M, R] = row.panels;
  const vL = isOn(L);
  const vM = isOn(M);
  const vR = isOn(R);
  const vis = row.panels.filter(isOn);

  row.panels.forEach((p) => p.el.classList.toggle("lw-off", !isOn(p)));
  row.sps.forEach((sp) => {
    sp.classList.add("lw-off");
    sp._t = null;
  });
  row.el.classList.toggle("lw-off", vis.length === 0);

  if (!vis.length) {
    row.el.style.gridTemplateColumns = "";
    return;
  }

  const fb = row.panels.find((p) => p.id === row.fallback);
  const flex = vM ? M : fb && isOn(fb) ? fb : vis[vis.length - 1];
  const [spL, spR] = row.sps;

  if (vM || vR) {
    if (!vL) spL._t = { key: L.key, dir: 1 };
    else if (L === flex) spL._t = { key: R.key, dir: -1 };
    else spL._t = { key: L.key, dir: 1 };
  }

  if (vR ? vM : vL || vM) spR._t = { key: R.key, dir: -1 };

  const tracks = [];
  let col = 1;
  const place = (el, track) => {
    el.style.gridColumn = String(col++);
    tracks.push(track);
  };
  const trackOf = (p) => (p === flex ? "minmax(0, 1fr)" : size[p.key] + "px");

  if (vL) place(L.el, trackOf(L));
  if (spL._t) {
    spL.classList.remove("lw-off");
    place(spL, SPLIT + "px");
  }
  if (vM) place(M.el, trackOf(M));
  if (spR._t) {
    spR.classList.remove("lw-off");
    place(spR, SPLIT + "px");
  }
  if (vR) place(R.el, trackOf(R));

  row.el.style.gridTemplateColumns = tracks.join(" ");
}

let rowSplit;

function applyVertical() {
  const wsOn = ROWS[0].panels.some(isOn);
  const mpOn = ROWS[1].panels.some(isOn);
  const mp = ROWS[1].el;
  rowSplit.classList.toggle("lw-off", !(wsOn && mpOn));
  if (!mpOn) return;
  if (wsOn) {
    mp.style.flex = "none";
    mp.style.height = size.bottomH + "px";
  } else {
    mp.style.flex = "1 1 0";
    mp.style.height = "auto";
  }
}

function applyAll() {
  ROWS.forEach(applyRow);
  applyVertical();
  document.querySelectorAll("[data-panel-toggle]").forEach((btn) => {
    const off = !!hidden[btn.dataset.panelToggle];
    btn.setAttribute("aria-pressed", off ? "false" : "true");
  });
}

function bindRowSplit() {
  rowSplit.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const startY = e.clientY;
    const base = size.bottomH;
    rowSplit.setPointerCapture(e.pointerId);
    rowSplit.classList.add("drag");
    document.body.classList.add("lw-drag-v");

    const move = (ev) => {
      const next = base - (ev.clientY - startY);
      const max = window.innerHeight - APP_MIN;
      size.bottomH = Math.round(Math.max(MIN.bottomH, Math.min(next, max)));
      applyVertical();
    };

    const up = () => {
      rowSplit.removeEventListener("pointermove", move);
      rowSplit.removeEventListener("pointerup", up);
      rowSplit.removeEventListener("pointercancel", up);
      rowSplit.classList.remove("drag");
      document.body.classList.remove("lw-drag-v");
      save();
    };

    rowSplit.addEventListener("pointermove", move);
    rowSplit.addEventListener("pointerup", up);
    rowSplit.addEventListener("pointercancel", up);
  });

  rowSplit.addEventListener("dblclick", () => {
    size.bottomH = DEF.bottomH;
    applyVertical();
    save();
  });
}

export function initResizer() {
  ROWS.forEach(setupRow);
  rowSplit = makeSplit("lw-row");
  $("toolbar").parentNode.insertBefore(rowSplit, $("toolbar"));
  bindRowSplit();

  document.querySelectorAll("[data-panel-toggle]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.panelToggle;
      hidden[id] = !hidden[id];
      applyAll();
      save();
    });
  });

  for (const k in size) size[k] = Math.max(MIN[k], size[k]);
  applyAll();
}

export function resetSizes() {
  size = { ...DEF };
  hidden = {};
  applyAll();
  try {
    localStorage.removeItem(KEY);
  } catch {}
}

export function togglePanel(id) {
  hidden[id] = !hidden[id];
  applyAll();
  save();
}

export function isPanelHidden(id) {
  return !!hidden[id];
}
