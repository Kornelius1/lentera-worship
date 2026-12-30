import { on } from "../core/bus.js";
import { MEDIA_FILTER, kindOf } from "./media-kinds.js";
import { itemName } from "../core/store.js";
import { createTree } from "../ui/tree.js";
import {
  itemEntries,
  bindList,
  renameItemWithUndo,
  removeItemsWithUndo,
  removeGroupWithUndo,
  renameGroupWithUndo,
} from "../ui/item-actions.js";
import { previewTile, air } from "../background/bg-slides-actions.js";
import * as G from "./bg-lib-store.js";

let tree = null;

const ad = {
  id: "explorer",
  find: G.findGroup,
  groupIndex: (id) => G.store.s.groups.findIndex((g) => g.id === id),
  copyIn: (gid, it) => G.store.copyIn(gid, it),
  moveItem: (from, iid, to, index) => G.store.moveItem(from, iid, to, index),
  removeItem: (gid, iid) => G.store.removeItem(gid, iid),
  restoreItems: (gid, entries) => G.store.restoreItems(gid, entries),
  updateItem: (gid, iid, patch) => {
    const ok = G.store.updateItem(gid, iid, patch);
    G.store.changed();
    return ok;
  },
  renameGroup: (id, n) => G.store.renameGroup(id, n),
  deleteGroup: (id) => G.store.deleteGroup(id),
  restoreGroup: (group, index) => G.store.restoreGroup(group, index),
  createGroup: (n) => G.store.createGroup(n),
  selection: () => ({
    gid: G.store.s.gid,
    iids: tree ? tree.selectedIds() : [],
  }),
  startRename: (gid, iid) => tree.startRename(gid, iid),
};

export function initExplorer() {
  tree = createTree({
    ids: {
      list: "ex-list",
      count: "ex-count",
      new: "ex-new",
      add: "ex-add-file",
      sort: "ex-sort",
      del: "ex-delete",
    },
    events: ["groups-changed", "selection-changed"],
    inputKinds: ["video"],
    groups: () => G.store.s.groups,
    readOnly: () => false,
    sel: () => ({ gid: G.store.s.gid, iid: G.store.s.iid }),
    itemName,
    filters: MEDIA_FILTER,
    kindOf,
    api: {
      selectGroup: G.selectGroup,
      selectItem: (gid, iid) => {
        G.selectItem(gid, iid);
        const it = G.selectedItem();
        if (it) previewTile(it);
      },
      createGroup: G.createGroup,
      addInput: G.addInput,
      renameGroup: (gid, name) => renameGroupWithUndo(ad, gid, name),
      deleteGroup: (gid) => removeGroupWithUndo(ad, gid),
      removeItems: (gid, iids) => removeItemsWithUndo(ad, gid, iids),
      moveItem: G.moveItem,
      sortGroup: G.sortGroup,
      addFiles: G.addFiles,
      renameItem: (gid, iid, name) => renameItemWithUndo(ad, gid, iid, name),
    },
    onActivate: (g, it) => air(it),
    contextMenu: (g, it) => {
      const sel = tree.selectedIds();
      const iids = sel.includes(it.id) ? sel : [it.id];
      return itemEntries(ad, g.id, iids);
    },
  });

  bindList(document.getElementById("ex-list"), ad);

  on("item-updated", (it) => {
    if (it.kind === "color") tree.render();
  });
}
