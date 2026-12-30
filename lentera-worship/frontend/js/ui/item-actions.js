import { setStatus } from "../core/utils.js";
import { itemName } from "../core/store.js";
import { showPopup } from "./popup-menu.js";
import { askConfirm } from "./confirm.js";

let clip = null;
const bound = [];

const undoStack = [];
const redoStack = [];
const MAX_UNDO = 50;
let historyQueue = Promise.resolve();

function pushUndo(label, undoFn, redoFn) {
  undoStack.push({ label, undo: undoFn, redo: redoFn });
  if (undoStack.length > MAX_UNDO) undoStack.shift();
  redoStack.length = 0;
}

async function step(from, to, key, name, done) {
  const entry = from.pop();
  if (!entry) return setStatus(`Tidak ada yang bisa di-${name}.`);
  try {
    if ((await entry[key]()) === false) {
      setStatus(`Gagal ${name}: ${entry.label}.`);
    } else {
      to.push(entry);
      setStatus(`${done}: ${entry.label}.`);
    }
  } catch (err) {
    console.warn(`${name} gagal:`, err);
    setStatus(`Gagal ${name}: ${entry.label}.`);
  }
  refreshCutMarks();
}

function enqueue(...args) {
  historyQueue = historyQueue.then(() => step(...args));
  return historyQueue;
}

export const undo = () =>
  enqueue(undoStack, redoStack, "undo", "undo", "Dibatalkan");
export const redo = () =>
  enqueue(redoStack, undoStack, "redo", "redo", "Diulangi");

const has = (ad, gid, iid) => !!ad.find(gid)?.items.some((x) => x.id === iid);

function snapshot(ad, gid, iids) {
  return (ad.find(gid)?.items || [])
    .map((item, index) => ({ index, item }))
    .filter((e) => iids.includes(e.item.id))
    .map((e) => ({ index: e.index, item: structuredClone(e.item) }));
}

async function removeAll(ad, gid, iids) {
  for (const iid of iids) await ad.removeItem(gid, iid);
  return iids.every((iid) => !has(ad, gid, iid));
}

async function restoreAll(ad, gid, entries) {
  await ad.restoreItems(gid, entries);
  return entries.every((e) => e.item.placeholder || has(ad, gid, e.item.id));
}

export function clearClip() {
  clip = null;
  refreshCutMarks();
}

export function refreshCutMarks() {
  for (const { list, ad } of bound) {
    for (const row of list.querySelectorAll(".ex-item")) {
      const cut =
        !!clip &&
        clip.mode === "cut" &&
        clip.store.id === ad.id &&
        clip.gid === row.dataset.gid &&
        clip.iids.includes(row.dataset.iid);
      row.classList.toggle("ex-cut", cut);
    }
  }
}

function setClip(mode, ad, gid, items) {
  clip = {
    mode,
    store: ad,
    gid,
    iids: items.map((x) => x.id),
    items: structuredClone(items),
  };
  setStatus(
    `${items.length} item ${mode === "cut" ? "dipotong" : "disalin"}. Paste di grup mana saja.`,
  );
  refreshCutMarks();
}

function newIds(ad, gid, before) {
  return (ad.find(gid)?.items || [])
    .map((x) => x.id)
    .filter((id) => !before.has(id));
}

export async function paste(ad, toGid) {
  if (!clip) return;
  const c = clip;
  if (!ad.find(toGid)) return;

  const ALLOWED = {
    explorer: ["image", "video", "input", "color"],
  };
  const allowed = ALLOWED[ad.id];
  if (allowed) {
    const bad = c.items.filter((it) => !allowed.includes(it.kind));
    if (bad.length) {
      return setStatus(
        `${bad.length} item tidak bisa dipaste ke explorer (hanya media dan warna).`,
      );
    }
  }

  if (c.mode === "cut" && c.store.id === ad.id && c.gid === toGid) {
    return setStatus("Item sudah ada di grup ini.");
  }

  let ok = 0;
  let dup = 0;

  if (c.mode === "cut" && c.store.id === ad.id) {
    const fromGid = c.gid;
    const moved = [];
    for (const entry of snapshot(ad, fromGid, c.iids)) {
      const r = await ad.moveItem(fromGid, entry.item.id, toGid);
      if (r === "ok") {
        ok++;
        moved.push(entry);
      } else if (r === "dup") dup++;
    }
    if (moved.length) {
      pushUndo(
        `pindah ${moved.length} item`,
        async () => {
          let success = true;
          for (const { index, item } of moved) {
            const r = await ad.moveItem(toGid, item.id, fromGid, index);
            if (r !== "ok") success = false;
          }
          return success;
        },
        async () => {
          let success = true;
          for (const { item } of moved) {
            const r = await ad.moveItem(fromGid, item.id, toGid);
            if (r !== "ok") success = false;
          }
          return success;
        },
      );
    }
  } else {
    const added = [];
    const accepted = [];
    for (const it of c.items) {
      const before = new Set((ad.find(toGid)?.items || []).map((x) => x.id));
      const r = await ad.copyIn(toGid, it);
      if (r === "ok") {
        ok++;
        accepted.push(it.id);
        added.push(...newIds(ad, toGid, before));
      } else if (r === "dup") {
        dup++;
        accepted.push(it.id);
      }
    }

    if (c.mode === "cut") {
      const srcStore = c.store;
      const srcGid = c.gid;
      let removed = snapshot(srcStore, srcGid, accepted);
      let pasted = [];
      for (const { item } of removed) {
        await srcStore.removeItem(srcGid, item.id);
      }
      if (removed.length || added.length) {
        pushUndo(
          `pindah ${removed.length} item`,
          async () => {
            pasted = snapshot(ad, toGid, added);
            if (!(await restoreAll(srcStore, srcGid, removed))) return false;
            return removeAll(ad, toGid, added);
          },
          async () => {
            const ids = removed.map((e) => e.item.id);
            removed = snapshot(srcStore, srcGid, ids);
            if (!(await restoreAll(ad, toGid, pasted))) return false;
            return removeAll(srcStore, srcGid, ids);
          },
        );
      }
    } else if (added.length) {
      let pasted = [];
      pushUndo(
        `salin ${added.length} item`,
        () => {
          pasted = snapshot(ad, toGid, added);
          return removeAll(ad, toGid, added);
        },
        () => restoreAll(ad, toGid, pasted),
      );
    }
  }

  if (c.mode === "cut") clip = null;
  refreshCutMarks();
  const verb = c.mode === "cut" ? "dipindah" : "disalin";
  setStatus(
    `${ok} item ${verb}${dup ? `, ${dup} sudah ada di grup tujuan` : ""}.`,
  );
}

async function deleteItems(ad, gid, items) {
  const g = ad.find(gid);
  const label =
    items.length === 1 ? `“${itemName(items[0])}”` : `${items.length} item`;
  const ok = await askConfirm({
    key: "delete",
    title: items.length === 1 ? "Delete item" : "Delete items",
    message: `Remove ${label} from “${g.name}”?\nThe original files on disk are not deleted.`,
  });
  if (!ok) return;

  await removeItemsWithUndo(
    ad,
    gid,
    items.map((x) => x.id),
  );
}

export async function removeItemsWithUndo(ad, gid, iids) {
  if (clip && clip.store.id === ad.id && clip.gid === gid) {
    clip.iids = clip.iids.filter((id) => !iids.includes(id));
    if (!clip.iids.length) clip = null;
  }

  const entries = snapshot(ad, gid, iids);
  for (const { item } of entries) await ad.removeItem(gid, item.id);

  let removed = entries.filter((e) => !has(ad, gid, e.item.id));
  if (removed.length) {
    const ids = removed.map((e) => e.item.id);
    pushUndo(
      `hapus ${removed.length} item`,
      () => restoreAll(ad, gid, removed),
      () => {
        removed = snapshot(ad, gid, ids);
        return removeAll(ad, gid, ids);
      },
    );
  }
  refreshCutMarks();
}

export function itemEntries(ad, gid, iids, extraFor) {
  const g = ad.find(gid);
  const items = iids
    .map((id) => g?.items.find((x) => x.id === id))
    .filter(Boolean);
  if (!items.length) return [];
  const one = items.length === 1 ? items[0] : null;

  const entries = one && extraFor ? [...extraFor(one)] : [];
  if (entries.length) entries.push({ sep: true });
  entries.push(
    { label: "Cut", run: () => setClip("cut", ad, gid, items) },
    { label: "Copy", run: () => setClip("copy", ad, gid, items) },
    { label: "Paste", disabled: !clip, run: () => paste(ad, gid) },
    { sep: true },
  );
  if (one && one.kind !== "color") {
    entries.push({
      label: "Rename",
      run: () => ad.startRename(gid, one.id),
    });
  }
  entries.push({
    label: items.length > 1 ? `Delete ${items.length} items` : "Delete",
    run: () => deleteItems(ad, gid, items),
  });
  return entries;
}

export function groupEntries(ad, gid) {
  const g = ad.find(gid);
  if (!g) return [];
  return [
    { label: "Paste", disabled: !clip, run: () => paste(ad, gid) },
    { sep: true },
    {
      label: "Rename",
      run: () => ad.startRename(gid),
    },
    {
      label: "Delete",
      run: async () => {
        const n = g.items.length;
        const ok = await askConfirm({
          key: "delete-group",
          title: "Delete group",
          message: n
            ? `Delete “${g.name}” and ALL ${n} item${n > 1 ? "s" : ""} inside it?\nThe original files on disk are not deleted.`
            : `Delete the empty group “${g.name}”?`,
        });
        if (!ok) return;
        await removeGroupWithUndo(ad, gid);
      },
    },
  ];
}

export async function removeGroupWithUndo(ad, gid) {
  if (clip && clip.store.id === ad.id && clip.gid === gid) clearClip();

  const current = ad.find(gid);
  if (!current) return;
  let group = structuredClone(current);
  let index = ad.groupIndex(gid);
  await ad.deleteGroup(gid);
  if (ad.find(gid)) return;

  pushUndo(
    `hapus grup “${group.name}”`,
    async () => {
      await ad.restoreGroup(group, index);
      return !!ad.find(gid);
    },
    async () => {
      const latest = ad.find(gid);
      if (!latest) return false;
      group = structuredClone(latest);
      index = ad.groupIndex(gid);
      await ad.deleteGroup(gid);
      return !ad.find(gid);
    },
  );
}

export function bindList(listEl, ad) {
  bound.push({ list: listEl, ad });
  new MutationObserver(refreshCutMarks).observe(listEl, { childList: true });

  listEl.addEventListener("contextmenu", (e) => {
    if (e.target.closest(".ex-item")) return;
    const grp = e.target.closest(".ex-group");
    if (!grp) return;
    e.preventDefault();
    showPopup(groupEntries(ad, grp.dataset.gid), {
      x: e.clientX,
      y: e.clientY,
    });
  });

  listEl.addEventListener("keydown", (e) => {
    if (e.target.closest(".ex-edit, input, textarea")) return;
    if (e.key === "Escape" && clip) return clearClip();
    if (!(e.ctrlKey || e.metaKey)) return;

    const k = e.key.toLowerCase();
    if (k === "z" || k === "y") {
      e.preventDefault();
      return k === "y" || e.shiftKey ? redo() : undo();
    }

    const sel = ad.selection();
    if (k === "c" || k === "x") {
      const g = sel.gid ? ad.find(sel.gid) : null;
      const items = g
        ? sel.iids.map((id) => g.items.find((x) => x.id === id)).filter(Boolean)
        : [];
      if (!items.length) return;
      e.preventDefault();
      setClip(k === "x" ? "cut" : "copy", ad, sel.gid, items);
    } else if (k === "v" && sel.gid) {
      e.preventDefault();
      paste(ad, sel.gid);
    }
  });
}

export async function renameItemWithUndo(ad, gid, iid, name) {
  const it = ad.find(gid)?.items.find((x) => x.id === iid);
  if (!it) return;
  const old = it.label ?? "";
  if (name === old) return;
  if (!(await ad.updateItem(gid, iid, { label: name }))) return;
  pushUndo(
    "ganti nama",
    () => ad.updateItem(gid, iid, { label: old }),
    () => ad.updateItem(gid, iid, { label: name }),
  );
}

export async function renameGroupWithUndo(ad, gid, name) {
  const old = ad.find(gid)?.name;
  const next = name.trim();
  if (old === undefined || !next || next === old) return;
  const apply = async (value) => {
    await ad.renameGroup(gid, value);
    return ad.find(gid)?.name === value;
  };
  if (!(await apply(next))) return;
  pushUndo(
    "ganti nama grup",
    () => apply(old),
    () => apply(next),
  );
}
