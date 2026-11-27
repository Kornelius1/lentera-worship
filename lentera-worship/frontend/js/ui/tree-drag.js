import { setStatus } from "../core/utils.js";
import { el } from "./tree-view.js";

export function createTreeDrag(list, { ro, group, moveItem, open, render, beforeStart }) {
  let drag = null;
  let suppressClick = false;

  function groupRowAt(x, y) {
    const e = document.elementFromPoint(x, y);
    const row = e && e.closest(".ex-row");
    if (!row || !list.contains(row)) return null;
    const gid = row.dataset.gid;
    return gid !== drag.gid && !ro(gid) ? gid : null;
  }

  function setDropTarget(gid) {
    if (drag.target === gid) return;
    list
      .querySelectorAll(".ex-group.drop")
      .forEach((r) => r.classList.remove("drop"));
    drag.target = gid;
    if (gid) {
      const r = list.querySelector(`.ex-group[data-gid="${gid}"]`);
      if (r) r.classList.add("drop");
    }
  }

  function endDrag() {
    document.removeEventListener("mousemove", onDragMove);
    document.removeEventListener("mouseup", onDragUp);
    document.removeEventListener("keydown", onDragKey, true);
    window.removeEventListener("blur", endDrag);
    document.querySelectorAll(".ex-ghost").forEach((g) => g.remove());
    list
      .querySelectorAll(".ex-group.drop")
      .forEach((r) => r.classList.remove("drop"));
    document.body.classList.remove("ex-dragging");
    drag = null;
  }

  function onDragMove(e) {
    if (!drag) return;
    if (!(e.buttons & 1)) return endDrag();
    if (!drag.on) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return;
      drag.on = true;
      drag.ghost = el("div", "ex-ghost", drag.name);
      document.body.appendChild(drag.ghost);
      document.body.classList.add("ex-dragging");
      window.getSelection()?.removeAllRanges();
    }
    drag.ghost.style.left = e.clientX + 12 + "px";
    drag.ghost.style.top = e.clientY + 8 + "px";
    setDropTarget(groupRowAt(e.clientX, e.clientY));
  }

  async function onDragUp() {
    if (!drag) return;
    const d = drag;
    endDrag();
    if (!d.on) return;
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    if (!d.target) return;
    const r = await moveItem(d.gid, d.iid, d.target);
    const name = (group(d.target) || {}).name || "";
    if (r === "ok") {
      open.add(d.target);
      render();
      setStatus(`${ro(d.gid) ? "Copied" : "Moved"} to “${name}”.`);
    } else if (r === "dup") {
      setStatus("That item already exists in the target group.");
    }
  }

  function onDragKey(e) {
    if (e.key === "Escape") endDrag();
  }

  function start(e) {
    if (e.button !== 0 || e.target.closest(".ex-edit")) return;
    const row = e.target.closest(".ex-item");
    if (!row) return;
    if (beforeStart) beforeStart();
    if (drag) endDrag();
    e.preventDefault();
    list.focus();
    drag = {
      gid: row.dataset.gid,
      iid: row.dataset.iid,
      name: row.textContent.trim(),
      x: e.clientX,
      y: e.clientY,
      on: false,
      ghost: null,
      target: null,
    };
    document.addEventListener("mousemove", onDragMove);
    document.addEventListener("mouseup", onDragUp);
    document.addEventListener("keydown", onDragKey, true);
    window.addEventListener("blur", endDrag);
  }

  return {
    start,
    isSuppressed: () => suppressClick,
  };
}