const ICON_KINDS = new Set(["image", "video", "audio", "text"]);

export const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

const RENAMABLE = (it) => it.kind !== "color";

function editInput(value, maxLength, onKey, onBlur) {
  const inp = el("input", "ex-edit");
  inp.value = value;
  inp.maxLength = maxLength;
  inp.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") onKey(true);
    else if (e.key === "Escape") onKey(false);
  });
  inp.addEventListener("blur", onBlur);
  return inp;
}

export function itemRow(
  g,
  it,
  selSet,
  itemName,
  { isEditing = false, onEndRename } = {},
) {
  const isSelected =
    selSet instanceof Set ? selSet.has(it.id) : selSet === it.id;
  const row = el("div", "ex-row ex-item" + (isSelected ? " sel" : ""));
  row.dataset.gid = g.id;
  row.dataset.iid = it.id;
  row.style.paddingLeft = "34px";

  if (it.kind === "color") {
    const sw = el("span", "ex-swatch");
    sw.style.background = it.src;
    row.appendChild(sw);
  } else if (it.kind === "input") {
    const ic = el("i", "fa-solid fa-video");
    ic.style.cssText =
      "width:14px;margin-right:6px;text-align:center;font-size:11px;opacity:.8";
    row.appendChild(ic);
  } else {
    row.appendChild(
      el("span", "ex-ico " + (ICON_KINDS.has(it.kind) ? it.kind : "file")),
    );
  }

  if (isEditing && onEndRename && RENAMABLE(it)) {
    const auto = it.kind === "text" && !it.label;
    const inp = editInput(
      auto ? "" : itemName(it),
      120,
      (save) => onEndRename(inp, g.id, it.id, save),
      () => onEndRename(inp, g.id, it.id, true),
    );
    inp.placeholder = auto ? itemName(it) : "";
    row.appendChild(inp);
  } else {
    row.appendChild(el("span", "ex-name", itemName(it)));
  }
  return row;
}

export function groupRow(
  g,
  { open, readOnly, sg, si, isEditing = false, onEndRename },
) {
  const row = el(
    "div",
    "ex-row ex-group" +
      (open ? " open" : "") +
      (readOnly ? " ro" : "") +
      (sg === g.id && !si ? " sel" : ""),
  );
  row.dataset.gid = g.id;
  row.append(el("span", "ex-twisty", "▸"));

  if (isEditing && onEndRename) {
    const inp = editInput(
      g.name,
      60,
      (save) => onEndRename(inp, g.id, null, save),
      () => onEndRename(inp, g.id, null, true),
    );
    row.appendChild(inp);
  } else {
    row.appendChild(el("span", "ex-name", g.name));
  }
  row.appendChild(el("span", "ex-n", String(g.items.length)));
  return row;
}

export function createRow(c, { isRendering, onFinish }) {
  const isGroup = c.type === "group";
  const row = el("div", "ex-row ex-creating");
  if (isGroup) row.appendChild(el("span", "ex-twisty", "▸"));
  else {
    row.style.paddingLeft = "34px";
    row.appendChild(el("span", "ex-ico file"));
  }

  const inp = el("input", "ex-edit");
  inp.maxLength = 60;
  inp.placeholder = isGroup ? "New Group" : "New slide";
  inp.value = c.value;
  inp.addEventListener("input", () => {
    c.value = inp.value;
  });
  inp.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") onFinish(true);
    else if (e.key === "Escape") onFinish(false);
  });
  inp.addEventListener("blur", () => {
    if (!isRendering()) onFinish(true);
  });
  row.appendChild(inp);
  return row;
}
