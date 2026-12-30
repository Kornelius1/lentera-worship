import { $, setStatus } from "../core/utils.js";
import { on } from "../core/bus.js";
import { openDialog } from "../core/tauri.js";
import { askConfirm } from "./confirm.js";
import { openInputDialog } from "./inputs.js";
import { showPopup, closePopup, popupOpenFor } from "./popup-menu.js";
import { el, itemRow, groupRow, createRow } from "./tree-view.js";
import { createTreeDrag } from "./tree-drag.js";

export { showPopup, closePopup };

const SORT_BY = [
  ["name", "Name"],
  ["added", "Date added"],
  ["kind", "Type"],
];
const SORT_DIR = [
  ["asc", "Ascending"],
  ["desc", "Descending"],
];

const RENAMABLE = (it) => it.kind !== "color";

export function createTree(cfg) {
  const list = $(cfg.ids.list);
  const open = new Set(cfg.openByDefault || []);
  const sortPref = new Map();
  const multiSel = new Set();
  let multiGid = null;
  let anchorIid = null;
  let editing = null;
  let explicitGroup = false;
  let creating = null;
  let rendering = false;

  const group = (gid) => cfg.groups().find((g) => g.id === gid);
  const ro = (gid) => cfg.readOnly(gid);

  const pickWritable = () => {
    const g = group(cfg.sel().gid);
    return g && !ro(g.id) ? g : cfg.groups().find((x) => !ro(x.id)) || null;
  };

  function resetMultiSel() {
    multiSel.clear();
    anchorIid = null;
  }

  function selectOnly(gid, iid) {
    multiGid = gid;
    multiSel.clear();
    if (iid) multiSel.add(iid);
    anchorIid = iid ?? null;
  }

  function syncMultiSel(gid, si) {
    if (multiGid !== gid) {
      multiGid = gid;
      resetMultiSel();
    }
    const g = group(gid);
    if (!g) return resetMultiSel();
    const valid = new Set(g.items.map((x) => x.id));
    for (const id of [...multiSel]) {
      if (!valid.has(id)) multiSel.delete(id);
    }
    if (si && valid.has(si)) {
      if (!multiSel.size) multiSel.add(si);
      if (!anchorIid || !valid.has(anchorIid)) anchorIid = si;
    } else if (!si) {
      resetMultiSel();
    }
  }

  function setSingleSelection(gid, iid) {
    selectOnly(gid, iid);
    cfg.api.selectItem(gid, iid);
    render();
  }

  function handleItemClick(e, gid, iid) {
    const g = group(gid);
    if (!g) return;
    if (multiGid !== gid) {
      multiGid = gid;
      resetMultiSel();
    }

    const ctrl = e.ctrlKey || e.metaKey;

    if (e.shiftKey && anchorIid) {
      const ids = g.items.map((x) => x.id);
      const a = ids.indexOf(anchorIid);
      const b = ids.indexOf(iid);
      if (a >= 0 && b >= 0) {
        if (!ctrl) multiSel.clear();
        const [lo, hi] = a <= b ? [a, b] : [b, a];
        for (let k = lo; k <= hi; k++) multiSel.add(ids[k]);
        cfg.api.selectItem(gid, iid);
        render();
        return;
      }
    }

    if (ctrl) {
      if (multiSel.has(iid)) {
        multiSel.delete(iid);
      } else {
        multiSel.add(iid);
        anchorIid = iid;
      }
      const nextPrimary = multiSel.has(iid) ? iid : [...multiSel].pop() || null;
      if (nextPrimary) cfg.api.selectItem(gid, nextPrimary);
      else cfg.api.selectGroup(gid);
      render();
      return;
    }

    setSingleSelection(gid, iid);
  }

  function startCreate(c) {
    creating = { ...c, value: "" };
    if (c.gid) open.add(c.gid);
    render();
  }

  async function finishCreate(commit) {
    if (!creating) return;
    const c = creating;
    creating = null;
    const name = c.value.trim();
    if (commit && name) {
      try {
        if (c.type === "group") {
          const g = await cfg.api.createGroup(name);
          if (g) open.add(g.id);
        } else if (cfg.api.addBlank) {
          open.add(c.gid);
          const it = await cfg.api.addBlank(c.gid, name);
          if (it) setSingleSelection(c.gid, it.id);
        }
      } catch {
        setStatus("Gagal membuat item.");
      }
    }
    render();
  }

  function openAddMenu() {
    const btn = $(cfg.ids.add);
    if (popupOpenFor(btn)) return closePopup();

    const kinds = cfg.api.addInput ? cfg.inputKinds || ["video"] : [];
    if (!cfg.api.addBlank && !kinds.length) return addFilesToSelected();

    const entries = [];
    if (cfg.api.addBlank) {
      const target = pickWritable();
      entries.push({
        label: target ? "New Slide" : "New Slide (Create a group first)",
        disabled: !target,
        run: () => startCreate({ type: "slide", gid: target.id }),
      });
    }
    entries.push({ label: "Upload file…", run: addFilesToSelected });
    if (kinds.length) {
      entries.push({ sep: true });
      for (const k of kinds) {
        entries.push({
          label: "Video Input…",
          run: () => addInputToSelected(k, kinds),
        });
      }
    }
    showPopup(entries, { anchor: btn });
  }

  function addInputToSelected(kind, kinds) {
    openInputDialog(
      kind,
      async (c) => {
        const g = pickWritable() || (await cfg.api.createGroup("Default"));
        if (!g) return;
        open.add(g.id);
        await cfg.api.addInput(g.id, c);
        render();
      },
      kinds,
    );
  }

  function startRename(gid, iid = null) {
    if (ro(gid)) return setStatus("This group is read-only.");
    if (iid) {
      const it = group(gid)?.items.find((x) => x.id === iid);
      if (!it || !RENAMABLE(it)) return;
    }
    editing = { gid, iid };
    render();
  }

  function endRename(inp, gid, iid, save) {
    if (!editing || editing.gid !== gid || editing.iid !== iid) return;
    editing = null;
    const name = inp.value.trim();
    const it = iid ? group(gid)?.items.find((x) => x.id === iid) : null;
    const isText = it?.kind === "text";
    if (save && (name || isText)) {
      if (iid) cfg.api.renameItem(gid, iid, name);
      else cfg.api.renameGroup(gid, name);
    }
    render();
  }

  function appendCreateRow() {
    list.appendChild(
      createRow(creating, {
        isRendering: () => rendering,
        onFinish: finishCreate,
      }),
    );
  }

  function render() {
    rendering = true;
    list.replaceChildren();
    rendering = false;
    const groups = cfg.groups();
    const cnt = $(cfg.ids.count);
    if (cnt) cnt.textContent = groups.length ? `(${groups.length})` : "";
    if (!groups.length && !creating) {
      list.appendChild(
        el("p", "ex-empty", "No groups yet. Click the folder icon above."),
      );
      return;
    }
    const { gid: sg, iid: si } = cfg.sel();
    syncMultiSel(sg, si);
    for (const g of groups) {
      const activeSel = g.id === sg && multiSel.size ? multiSel : si;
      list.appendChild(
        groupRow(g, {
          open: open.has(g.id),
          readOnly: ro(g.id),
          sg,
          si: g.id === sg && multiSel.size ? [...multiSel][0] : si,
          isEditing: editing?.gid === g.id && !editing.iid,
          onEndRename: endRename,
        }),
      );
      if (!open.has(g.id)) continue;
      for (const it of g.items) {
        list.appendChild(
          itemRow(g, it, activeSel, cfg.itemName, {
            isEditing: editing?.gid === g.id && editing.iid === it.id,
            onEndRename: endRename,
          }),
        );
      }
      if (creating?.type === "slide" && creating.gid === g.id) {
        appendCreateRow();
      }
    }
    if (creating?.type === "group") appendCreateRow();

    const inp = list.querySelector(".ex-edit");
    if (inp) {
      inp.focus();
      if (creating) inp.setSelectionRange(inp.value.length, inp.value.length);
      else inp.select();
    }
  }

  async function deleteSelected() {
    const { gid, iid } = cfg.sel();
    const g = group(gid);
    if (!g) return setStatus("Pilih item atau grup yang ingin dihapus.");
    if (ro(g.id)) return setStatus("This group is read-only.");

    const targets = multiSel.size
      ? g.items.filter((x) => multiSel.has(x.id))
      : iid
        ? g.items.filter((x) => x.id === iid)
        : [];

    if (targets.length) {
      const label =
        targets.length === 1
          ? `“${cfg.itemName(targets[0])}”`
          : `${targets.length} selected items`;
      const ok = await askConfirm({
        key: "delete",
        title: targets.length === 1 ? "Delete item" : "Delete items",
        message: `Remove ${label} from “${g.name}”?\nThe original files on disk are not deleted.`,
      });
      if (!ok) return;
      resetMultiSel();
      await cfg.api.removeItems(
        g.id,
        targets.map((x) => x.id),
      );
      return;
    }

    if (!explicitGroup) {
      return setStatus("Pilih item atau grup yang ingin dihapus.");
    }
    const n = g.items.length;
    const ok = await askConfirm({
      key: "delete-group",
      title: "Delete group",
      message: n
        ? `Delete “${g.name}” and ALL ${n} item${n > 1 ? "s" : ""} inside it?\nThe original files on disk are not deleted.`
        : `Delete the empty group “${g.name}”?`,
    });
    if (ok) await cfg.api.deleteGroup(g.id);
  }

  async function tagSelected(gid, tag) {
    for (const iid of [...multiSel]) await cfg.api.setTag(gid, iid, tag);
    render();
  }

  async function addFilesToSelected() {
    const g = pickWritable() || (await cfg.api.createGroup("Default"));
    if (!g) return;
    const r = await openDialog({ multiple: true, filters: cfg.filters });
    if (!r) return;
    const paths = Array.isArray(r) ? r : [r];
    open.add(g.id);
    await cfg.api.addFiles(g.id, paths);
    const pref = sortPref.get(g.id);
    if (pref) await cfg.api.sortGroup(g.id, pref.by, pref.dir);
    render();
  }

  function openSortMenu() {
    const btn = $(cfg.ids.sort);
    if (popupOpenFor(btn)) return closePopup();
    const g = group(cfg.sel().gid);
    if (!g) return setStatus("Select a group first.");
    if (ro(g.id)) return setStatus("This group is read-only.");
    const pref = { ...(sortPref.get(g.id) || { by: "name", dir: "asc" }) };
    const apply = () => {
      sortPref.set(g.id, pref);
      cfg.api.sortGroup(g.id, pref.by, pref.dir);
      open.add(g.id);
      render();
    };
    const option = (key, value, label) => ({
      label,
      dot: pref[key] === value,
      run: () => {
        pref[key] = value;
        apply();
      },
    });
    showPopup(
      [
        ...SORT_BY.map(([by, label]) => option("by", by, label)),
        { sep: true },
        ...SORT_DIR.map(([dir, label]) => option("dir", dir, label)),
      ],
      { anchor: btn },
    );
  }

  const dragCtl = createTreeDrag(list, {
    ro,
    group,
    moveItem: cfg.api.moveItem,
    open,
    render,
    beforeStart: () => {
      if (creating) finishCreate(true);
    },
  });

  list.addEventListener("click", (e) => {
    if (dragCtl.isSuppressed() || e.target.closest(".ex-edit")) return;
    const row = e.target.closest(".ex-row");
    if (!row || row.classList.contains("ex-creating")) return;
    const gid = row.dataset.gid;
    if (row.dataset.iid) {
      explicitGroup = false;
      return handleItemClick(e, gid, row.dataset.iid);
    }
    if (e.target.closest(".ex-twisty")) {
      open.has(gid) ? open.delete(gid) : open.add(gid);
      return render();
    }
    explicitGroup = true;
    resetMultiSel();
    open.add(gid);
    cfg.api.selectGroup(gid);
    render();
  });

  list.addEventListener("mousedown", dragCtl.start);

  list.addEventListener("dblclick", (e) => {
    if (e.target.closest(".ex-edit")) return;
    const item = e.target.closest(".ex-item");
    if (item) return startRename(item.dataset.gid, item.dataset.iid);
    const grp = e.target.closest(".ex-group");
    if (grp) startRename(grp.dataset.gid);
  });

  list.addEventListener("contextmenu", (e) => {
    const row = e.target.closest(".ex-item");
    if (!row || !cfg.contextMenu) return;
    e.preventDefault();
    const g = group(row.dataset.gid);
    const it = g?.items.find((x) => x.id === row.dataset.iid);
    if (!it) return;
    if (!multiSel.has(it.id)) setSingleSelection(g.id, it.id);

    const entries = [...(cfg.contextMenu(g, it) || [])];
    if (multiSel.size > 1 && cfg.api.setTag) {
      const presets = cfg.tagPresets?.() || [];
      entries.push({ sep: true });
      entries.push({
        label: `Set tag (${multiSel.size} items)`,
        submenu: [
          ...presets.map((t) => ({
            label: t.name,
            color: t.color,
            run: () => tagSelected(g.id, t),
          })),
          { sep: true },
          { label: "Clear tag", run: () => tagSelected(g.id, null) },
        ],
      });
    }
    if (entries.length) showPopup(entries, { x: e.clientX, y: e.clientY });
  });

  list.addEventListener("keydown", (e) => {
    if (e.target.closest(".ex-edit")) return;
    if (e.key.startsWith("Arrow") || e.key === " ") e.stopPropagation();
    const { gid, iid } = cfg.sel();
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      const g = group(gid);
      if (g && g.items.length) {
        e.preventDefault();
        open.add(g.id);
        multiGid = g.id;
        multiSel.clear();
        for (const it of g.items) multiSel.add(it.id);
        anchorIid = g.items[0].id;
        if (!iid) cfg.api.selectItem(g.id, g.items[0].id);
        render();
      }
      return;
    }
    if (e.key === "F2" && gid) startRename(gid, iid ?? null);
    else if (e.key === "Delete") deleteSelected();
  });

  const act = (id, fn) =>
    $(id).addEventListener("click", (e) => {
      e.stopPropagation();
      fn();
    });
  act(cfg.ids.new, () => startCreate({ type: "group" }));
  act(cfg.ids.add, openAddMenu);
  act(cfg.ids.sort, openSortMenu);
  act(cfg.ids.del, deleteSelected);

  cfg.events.forEach((ev) => on(ev, render));
  const { gid } = cfg.sel();
  if (gid) open.add(gid);
  render();

  return {
    render,
    openGroup: (id) => open.add(id),
    selectedIds: () => [...multiSel],
    startRename,
  };
}
