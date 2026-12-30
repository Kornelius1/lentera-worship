import { state } from "../core/state.js";
import { emit, on } from "../core/bus.js";
import { $, setStatus } from "../core/utils.js";
import { LIB_FILTER, libKindOf } from "./media-kinds.js";
import { createTree } from "../ui/tree.js";
import { pick } from "../background/bg-slides.js";
import {
  showGroupSlides,
  showSlide,
  initBlankDeck,
} from "../sorter/fg-slides.js";
import { mergeTags } from "./fg-tag-presets.js";
import { itemName } from "../core/store.js";
import { createRemoteStore } from "../core/remote-store.js";
import {
  itemEntries,
  bindList,
  renameItemWithUndo,
  removeItemsWithUndo,
  removeGroupWithUndo,
  renameGroupWithUndo,
  undo,
  redo,
} from "../ui/item-actions.js";

export const lib = createRemoteStore({ name: "lib", prefix: "library" });

const ad = {
  id: "library",
  find: lib.find,
  groupIndex: (id) => lib.s.groups.findIndex((g) => g.id === id),
  copyIn: (gid, it) => lib.copyIn(gid, it),
  moveItem: (from, iid, to, index) => lib.moveItem(from, iid, to, index),
  removeItem: (gid, iid) => lib.removeItem(gid, iid),
  restoreItems: (gid, entries) => lib.restoreItems(gid, entries),
  updateItem: (gid, iid, patch) => lib.updateItem(gid, iid, patch),
  renameGroup: (id, n) => lib.renameGroup(id, n),
  deleteGroup: (id) => lib.deleteGroup(id),
  restoreGroup: (group, index) => lib.restoreGroup(group, index),
  createGroup: (n) => lib.createGroup(n),
  selection: () => ({
    gid: lib.s.gid,
    iids: tree ? tree.selectedIds() : [],
  }),
  startRename: (gid, iid) => tree.startRename(gid, iid),
};

let tree = null;
let syncing = false;
let shownGid = null;
let query = "";
let findBox = null;

const lc = (s) => String(s || "").toLowerCase();

const textOf = (it) =>
  it.kind === "text"
    ? it.text
    : it.kind === "slide"
      ? it.slide?.content || ""
      : "";

const isVideoInput = (it) => it.kind === "input" && it.input?.media === "video";

const contentOf = (layers) =>
  layers
    .filter((l) => l.kind === "text" && l.text)
    .map((l) => l.text)
    .join("\n");

function libExtra(it) {
  if (it.kind === "image" || it.kind === "video") {
    return [{ label: "Use as background", run: () => pick(it.src, it.kind) }];
  }
  if (isVideoInput(it)) {
    return [
      {
        label: "Use as background",
        run: () => pick(it.src, it.kind, it.input),
      },
      { label: "Add to slide", run: () => addInputLayer(it) },
    ];
  }
  return [];
}

function visibleGroups() {
  const q = lc(query).trim();
  if (!q) return lib.s.groups;
  const out = [];
  for (const g of lib.s.groups) {
    if (lc(g.name).includes(q)) {
      out.push(g);
      continue;
    }
    const items = g.items.filter(
      (it) => lc(itemName(it)).includes(q) || lc(textOf(it)).includes(q),
    );
    if (items.length) out.push({ ...g, items });
  }
  return out;
}

function applyFind() {
  if (query.trim()) for (const g of visibleGroups()) tree.openGroup(g.id);
  renderLibrary();
}

export function openLibraryFind() {
  findBox.hidden = false;
  findBox.focus();
  findBox.select();
}

function closeFind() {
  query = "";
  findBox.value = "";
  findBox.hidden = true;
  applyFind();
  $("lib-list").focus();
}

function initFind() {
  findBox = document.createElement("input");
  findBox.type = "text";
  findBox.id = "lib-find";
  findBox.placeholder = "Find in library…";
  findBox.autocomplete = "off";
  findBox.spellcheck = false;
  findBox.hidden = true;
  $("lib-list").before(findBox);

  findBox.addEventListener("input", () => {
    query = findBox.value;
    applyFind();
  });
  findBox.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeFind();
  });
  findBox.addEventListener("blur", () => {
    if (!findBox.value.trim()) closeFind();
  });
  document.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "f") return;
    if (document.querySelector("dialog[open]")) return;
    e.preventDefault();
    openLibraryFind();
  });
}

function withSync(fn) {
  if (syncing) return;
  syncing = true;
  try {
    fn();
  } finally {
    syncing = false;
  }
}

async function withSyncAsync(fn) {
  if (syncing) return;
  syncing = true;
  try {
    await fn();
  } finally {
    syncing = false;
  }
}

let writeQ = Promise.resolve();
let pendingWrites = 0;

function queueWrite(fn) {
  pendingWrites++;
  syncing = true;
  writeQ = writeQ
    .then(fn)
    .catch(console.error)
    .finally(() => {
      if (--pendingWrites === 0) syncing = false;
    });
}

export async function deleteActiveSlide() {
  const i = state.activeIndex;
  const s = state.slides[i];
  if (!s) return setStatus("Select a slide first.");
  if (!s.itemId || !shownGid) {
    return setStatus("This slide is not stored in the library.");
  }

  const next = state.slides[i + 1] ?? state.slides[i - 1];
  if (next?.itemId) lib.selectItem(shownGid, next.itemId);

  await removeItemsWithUndo(ad, shownGid, [s.itemId]);
  setStatus("Slide deleted.");
}

export function refreshGrid() {
  withSync(() => {
    const g = lib.find(lib.s.gid);
    shownGid = g ? g.id : null;
    if (!g) return initBlankDeck();
    showGroupSlides(g);
    selectInGrid();
  });
}

function selectInGrid() {
  if (!lib.s.iid) return;
  const idx = state.slides.findIndex((s) => s.itemId === lib.s.iid);
  if (idx >= 0) showSlide(idx, false);
}

function onLibSelection() {
  if (lib.s.gid !== shownGid) return refreshGrid();
  const it = lib.selectedItem();
  if (it && ["image", "video", "input"].includes(it.kind)) return;
  selectInGrid();
}

async function syncBundle() {
  const slides = state.slides;
  if (!slides.length) return;
  const g = await lib.ensureGroup(state.bundleName || "Bundle");
  if (!g) return;

  await lib.replaceSlides(
    g.id,
    "bundle",
    slides.map((s) => {
      const first = (s.content || "").trim().split("\n")[0].slice(0, 40);
      return {
        label: first || `Slide ${s.slide_number}`,
        tag: resolveTag(s.group_name) ?? undefined,
        slide: s,
      };
    }),
  );

  const seen = new Set();
  const media = [];
  for (const s of slides) {
    for (const l of s.layers || []) {
      if (l.kind !== "video" && l.kind !== "image") continue;
      if (l.status !== "OK" || !l.path || seen.has(l.path)) continue;
      seen.add(l.path);
      media.push({ kind: l.kind, src: l.path, origin: "bundle" });
    }
  }
  if (media.length) await lib.copyInMany(g.id, media);

  tree.openGroup(g.id);
  lib.s.gid = g.id;
  lib.s.iid = null;
  renderLibrary();
}

const curSlide = () => state.slides[state.activeIndex];

function addLayer(layer, { onTop = false, message }) {
  const slide = curSlide();
  if (!slide) return setStatus("Select a slide first.");
  slide.layers = slide.layers || [];
  const pickZ = onTop ? Math.max : Math.min;
  const edge = slide.layers.reduce((z, l) => pickZ(z, l.z), 0);
  slide.layers.push({
    z: onTop ? edge + 1 : edge - 1,
    rect: { x: 0, y: 0, w: 100, h: 100 },
    rotation: 0,
    opacity: 1,
    path: null,
    status: "OK",
    inner: null,
    scale: "SCALE_BEHAVIOR_FIT",
    muted: true,
    looped: true,
    stop_on_clear: null,
    color: null,
    text: null,
    ...layer,
  });
  if (layer.kind === "text") slide.content = contentOf(slide.layers);
  emit("layer:added", slide.layers.length - 1);
  setStatus(`${message} ${slide.slide_number}.`);
}

function addMediaLayer(it) {
  addLayer({ kind: it.kind, path: it.src }, { message: "Added to slide" });
}

function addInputLayer(it) {
  if (!isVideoInput(it)) return;
  addLayer(
    { kind: "input", looped: null, input: it.input },
    { message: "Added to slide" },
  );
}

function addTextLayer(text) {
  addLayer(
    {
      kind: "text",
      text,
      rect: { x: 10, y: 25, w: 80, h: 50 },
      status: null,
      scale: null,
      muted: null,
      looped: null,
      style: null,
    },
    { onTop: true, message: "Text added to slide" },
  );
}

export function renderLibrary() {
  if (tree) tree.render();
}

function storedItem(itemId, groupId) {
  if (!itemId) return null;
  const gid = groupId ?? lib.s.gid;
  const it = lib.find(gid)?.items.find((x) => x.id === itemId);
  return it ? { gid, it } : null;
}

function saveSlide(gid, iid, slide) {
  queueWrite(() => lib.updateItem(gid, iid, { slide }));
}

function onStageText({ index, itemId, groupId, text }) {
  const found = storedItem(itemId, groupId);
  if (!found) return;
  saveSlide(found.gid, itemId, {
    ...(found.it.slide || state.slides[index] || {}),
    stageText: text,
  });
}

function onSlideEdited({ index, itemId, groupId, layers }) {
  const s = state.slides[index];
  if (s) {
    s.layers = structuredClone(layers);
    s.content = contentOf(s.layers);
  }
  const found = storedItem(itemId, groupId);
  if (!found) return;
  saveSlide(found.gid, itemId, {
    ...(found.it.slide || s || {}),
    layers: structuredClone(layers),
    stageText: s?.stageText ?? found.it.slide?.stageText ?? "",
    content: contentOf(layers),
  });
}

function onGridKey(e) {
  if (e.target.closest("input, textarea, [contenteditable]")) return;
  if (e.key === "Delete") {
    e.preventDefault();
    return deleteActiveSlide();
  }
  if (!(e.ctrlKey || e.metaKey)) return;
  const k = e.key.toLowerCase();
  if (k !== "z" && k !== "y") return;
  e.preventDefault();
  return k === "y" || e.shiftKey ? redo() : undo();
}

export function initLibrary() {
  tree = createTree({
    ids: {
      list: "lib-list",
      count: "lib-count",
      new: "lib-new",
      add: "lib-add",
      sort: "lib-sort",
      del: "lib-del",
    },
    events: ["lib-changed", "lib-selection"],
    openByDefault: [],
    groups: visibleGroups,
    readOnly: () => !!query.trim(),
    sel: () => ({ gid: lib.s.gid, iid: lib.s.iid }),
    itemName,
    filters: LIB_FILTER,
    tagPresets: () =>
      mergeTags(
        lib.s.groups.flatMap((g) =>
          g.items.map((it) => it.tag).filter(Boolean),
        ),
      ),
    kindOf: libKindOf,
    api: {
      selectGroup: lib.selectGroup,
      selectItem: (gid, iid) => {
        lib.selectItem(gid, iid);
        const it = lib.find(gid)?.items.find((x) => x.id === iid);
        const t = it ? textOf(it) : "";
        if (t) setStatus(t.replace(/\s+/g, " ").slice(0, 120));
      },
      createGroup: lib.createGroup,
      addInput: lib.addInput,
      renameGroup: (gid, name) => renameGroupWithUndo(ad, gid, name),
      deleteGroup: (gid) => removeGroupWithUndo(ad, gid),
      removeItems: (gid, iids) => removeItemsWithUndo(ad, gid, iids),
      sortGroup: lib.sortGroup,
      addFiles: (gid, paths) => lib.addFiles(gid, paths, libKindOf),
      addBlank: lib.addBlank,
      moveItem: lib.moveItem,
      setTag: (gid, iid, tag) => lib.setTag(gid, iid, tag),
      renameItem: (gid, iid, name) => renameItemWithUndo(ad, gid, iid, name),
    },
    onActivate: (g, it) => {
      const t = textOf(it);
      if (t) addTextLayer(t);
      else if (it.kind === "image" || it.kind === "video") addMediaLayer(it);
      else if (isVideoInput(it)) addInputLayer(it);
    },
    contextMenu: (g, it) => {
      const sel = tree.selectedIds();
      const iids = sel.includes(it.id) ? sel : [it.id];
      return itemEntries(ad, g.id, iids, libExtra);
    },
  });

  on("lib-changed", refreshGrid);
  on("lib-selection", onLibSelection);
  on("bundle:imported", async () => {
    await withSyncAsync(syncBundle);
    refreshGrid();
  });
  on("tag:set", async ({ groupId, itemId, tag }) => {
    let ok = false;
    await withSyncAsync(async () => {
      ok = await lib.setTag(groupId, itemId, tag);
    });
    if (ok) emit("tag:applied", { itemId, tag });
  });
  on("slide:stage-text", onStageText);
  on("slide:edited", onSlideEdited);
  $("slide-grid").addEventListener("keydown", onGridKey);

  bindList($("lib-list"), ad);
  initFind();
}
