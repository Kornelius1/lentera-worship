import { emit } from "./bus.js";
import { invoke } from "./tauri.js";

export const uid = () =>
  crypto.randomUUID
    ? crypto.randomUUID()
    : Date.now().toString(36) + Math.random().toString(36).slice(2);

const collator = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});

export const itemName = (it) =>
  it.kind === "color"
    ? it.src
    : it.label ||
      (it.kind === "input"
        ? it.input?.name || "Input"
        : it.kind === "slide"
          ? (it.slide?.content || "").trim().split("\n")[0].slice(0, 30) ||
            (it.text || "").slice(0, 30) ||
            "Slide"
          : it.kind === "text"
            ? (it.text || "").slice(0, 30)
            : it.src.split(/[\\/]/).pop());

export const sameItem = (a, b) =>
  a.kind === b.kind &&
  (a.kind === "slide"
    ? a.id === b.id
    : a.kind === "text"
      ? a.text === b.text
      : a.src === b.src);

const base = () => ({
  id: uid(),
  src: "",
  text: "",
  label: "",
  loop: true,
  mute: true,
  scale: "fill",
  opacity: 1,
  added: Date.now(),
});

export const newBlank = (name) => ({ ...base(), kind: "slide", label: name });

export function createStore({
  name,
  loadCmd,
  saveCmd,
  events = {},
  quietUpdate = false,
}) {
  const s = { groups: [], gid: null, iid: null };
  const evChanged = events.changed || `${name}-changed`;
  const evSel = events.selection || `${name}-selection`;

  const find = (id) => s.groups.find((g) => g.id === id);
  const findItem = (gid, iid) => find(gid)?.items.find((x) => x.id === iid);
  const selectedGroup = () => find(s.gid);
  const selectedItem = () => findItem(s.gid, s.iid);

  let timer;
  let chain = Promise.resolve();

  function persist() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const store = structuredClone({ groups: s.groups });
      chain = chain
        .then(() => invoke(saveCmd, { store }))
        .catch((err) => console.warn(`failed to save ${name}:`, err));
    }, 300);
  }

  function changed() {
    persist();
    emit(evChanged);
  }

  async function load() {
    let store = null;
    try {
      store = await invoke(loadCmd);
    } catch (err) {
      console.warn(`failed to load ${name}:`, err);
    }
    s.groups = store && Array.isArray(store.groups) ? store.groups : [];
    s.gid = s.groups.length ? s.groups[0].id : null;
    s.iid = null;
    return !!store;
  }

  function selectGroup(id) {
    if (s.gid === id && s.iid === null) return;
    s.gid = id;
    s.iid = null;
    emit(evSel);
  }

  function selectItem(gid, iid) {
    s.gid = gid;
    s.iid = iid;
    emit(evSel);
  }

  function createGroup(n = "Grup baru") {
    const g = { id: uid(), name: n, items: [] };
    s.groups.push(g);
    s.gid = g.id;
    s.iid = null;
    changed();
    emit(evSel);
    return g;
  }

  function renameGroup(id, n) {
    const g = find(id);
    if (!g || !n.trim()) return;
    g.name = n.trim();
    changed();
  }

  function deleteGroup(id) {
    const i = s.groups.findIndex((g) => g.id === id);
    if (i < 0) return;
    s.groups.splice(i, 1);
    if (s.gid === id) {
      const n = s.groups[Math.min(i, s.groups.length - 1)];
      s.gid = n ? n.id : null;
      s.iid = null;
      emit(evSel);
    }
    changed();
  }

  function restoreGroup(group, index) {
    if (find(group.id)) return false;
    s.groups.splice(
      Math.min(index, s.groups.length),
      0,
      structuredClone(group),
    );
    if (!s.gid) {
      s.gid = group.id;
      s.iid = null;
      emit(evSel);
    }
    changed();
    return true;
  }

  function addFiles(gid, paths, kindFn) {
    const g = find(gid);
    if (!g) return 0;
    let n = 0;
    for (const p of paths) {
      const it = { ...base(), src: p, kind: kindFn(p) };
      if (!it.kind || g.items.some((x) => sameItem(x, it))) continue;
      g.items.push(it);
      n++;
    }
    if (n) changed();
    return n;
  }

  function addInput(gid, cfg) {
    const g = find(gid);
    if (!g) return null;
    const it = {
      ...base(),
      kind: "input",
      src: `input://${cfg.media}/${uid()}`,
      loop: false,
      input: cfg,
    };
    g.items.push(it);
    changed();
    return it;
  }

  function addBlank(gid, label) {
    const g = find(gid);
    if (!g) return null;
    const it = newBlank(label);
    g.items.push(it);
    changed();
    return it;
  }

  function replaceSlides(gid, origin, slides) {
    const g = find(gid);
    if (!g) return 0;
    g.items = g.items.filter(
      (x) => !(x.kind === "slide" && x.origin === origin),
    );
    for (const slide of slides) {
      g.items.push({ ...base(), kind: "slide", origin, ...slide });
    }
    changed();
    return slides.length;
  }

  function setTag(gid, iid, tag) {
    const it = findItem(gid, iid);
    if (!it) return false;
    if (tag) it.tag = { name: tag.name, color: tag.color };
    else delete it.tag;
    changed();
    return true;
  }

  function updateItem(gid, iid, patch) {
    const it = findItem(gid, iid);
    if (!it) return false;
    Object.assign(it, patch);
    if (quietUpdate) {
      persist();
      emit("item-updated", it);
    } else {
      changed();
    }
    return true;
  }

  function copyIn(gid, it) {
    const g = find(gid);
    if (!g) return null;
    if (g.items.some((x) => sameItem(x, it))) return "dup";
    g.items.push({ ...base(), ...it, id: uid(), added: Date.now() });
    changed();
    return "ok";
  }

  function removeItem(gid, iid) {
    const g = find(gid);
    if (!g) return;
    g.items = g.items.filter((it) => it.id !== iid);
    if (s.iid === iid) {
      s.iid = null;
      emit(evSel);
    }
    changed();
  }

  function restoreItems(gid, entries) {
    const g = find(gid);
    if (!g) return 0;
    let n = 0;
    const sorted = [...entries].sort((a, b) => a.index - b.index);
    for (const { index, item } of sorted) {
      if (g.items.some((x) => x.id === item.id || sameItem(x, item))) continue;
      g.items.splice(Math.min(index, g.items.length), 0, structuredClone(item));
      n++;
    }
    if (n) changed();
    return n;
  }

  function moveItem(fromId, iid, toId, index) {
    const a = find(fromId);
    const b = find(toId);
    if (!a || !b || a === b) return null;
    const i = a.items.findIndex((x) => x.id === iid);
    if (i < 0) return null;
    const it = a.items[i];
    if (b.items.some((x) => sameItem(x, it))) return "dup";
    a.items.splice(i, 1);
    const at = Number.isInteger(index)
      ? Math.min(index, b.items.length)
      : b.items.length;
    b.items.splice(at, 0, it);
    if (s.iid === iid) s.gid = toId;
    changed();
    emit(evSel);
    return "ok";
  }

  function sortGroup(gid, by, dir) {
    const g = find(gid);
    if (!g) return;
    const sign = dir === "desc" ? -1 : 1;
    const byName = (a, b) => collator.compare(itemName(a), itemName(b));
    const cmp = {
      name: byName,
      kind: (a, b) => collator.compare(a.kind, b.kind) || byName(a, b),
      added: (a, b) => (a.added || 0) - (b.added || 0) || byName(a, b),
    }[by];
    if (!cmp) return;
    g.items.sort((a, b) => sign * cmp(a, b));
    changed();
  }

  function ensureGroup(n) {
    let g = s.groups.find((x) => x.name === n);
    if (!g) {
      g = { id: uid(), name: n, items: [] };
      s.groups.push(g);
      changed();
    }
    return g;
  }

  return {
    s,
    find,
    selectedGroup,
    selectedItem,
    load,
    selectGroup,
    selectItem,
    createGroup,
    renameGroup,
    deleteGroup,
    restoreGroup,
    addFiles,
    addBlank,
    addInput,
    copyIn,
    removeItem,
    restoreItems,
    moveItem,
    sortGroup,
    ensureGroup,
    replaceSlides,
    setTag,
    updateItem,
    changed,
  };
}
