const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

const MARK = {
  check: ["fa-solid fa-square-check", "fa-regular fa-square"],
  radio: ["fa-solid fa-circle-dot", "fa-regular fa-circle"],
};

let popup = null;
let popupSub = null;
let popupAnchor = null;
let subTimer = null;

function closeSub() {
  clearTimeout(subTimer);
  if (popupSub) {
    popupSub.remove();
    popupSub = null;
  }
  if (popup)
    popup
      .querySelectorAll(".open-sub")
      .forEach((b) => b.classList.remove("open-sub"));
}

export function closePopup() {
  closeSub();
  if (!popup) return;
  popup.remove();
  popup = null;
  popupAnchor = null;
  document.removeEventListener("mousedown", popupOutside, true);
  document.removeEventListener("keydown", popupKey, true);
}

function popupOutside(e) {
  if (e.target.closest(".ex-menu")) return;
  if (popupAnchor && popupAnchor.contains(e.target)) return;
  closePopup();
}

function popupKey(e) {
  if (e.key === "Escape") closePopup();
}

export const popupOpenFor = (a) => !!popup && popupAnchor === a;

function openSub(btn, entries) {
  closeSub();
  btn.classList.add("open-sub");
  const s = el("div", "ex-menu ex-submenu");
  fillMenu(s, entries);
  s.addEventListener("mouseenter", () => clearTimeout(subTimer));
  document.body.appendChild(s);
  popupSub = s;

  const r = btn.getBoundingClientRect();
  let left = r.right - 2;
  if (left + s.offsetWidth > innerWidth - 4)
    left = Math.max(4, r.left - s.offsetWidth + 2);
  let top = r.top - 4;
  if (top + s.offsetHeight > innerHeight - 4)
    top = Math.max(4, innerHeight - s.offsetHeight - 4);
  s.style.left = left + "px";
  s.style.top = top + "px";
}

function fillMenu(m, entries) {
  for (const e of entries) {
    if (e.sep) {
      m.appendChild(el("div", "ex-menu-sep"));
      continue;
    }
    const b = el("button", "ex-menu-i");
    b.disabled = !!e.disabled;

    const kind = "check" in e ? "check" : "radio" in e ? "radio" : null;
    const dot = el("span", "ex-menu-dot");
    if (kind) {
      const on = !!e[kind];
      const icon = el("i", MARK[kind][on ? 0 : 1]);
      icon.setAttribute("aria-hidden", "true");
      dot.appendChild(icon);
      dot.classList.add("is-mark");
      b.setAttribute(
        "role",
        kind === "check" ? "menuitemcheckbox" : "menuitemradio",
      );
      b.setAttribute("aria-checked", String(on));
    } else {
      dot.textContent = e.dot ? "●" : "";
      if (e.dot && e.color) dot.style.color = e.color;
    }
    if (e.color) b.style.boxShadow = `inset 3px 0 0 ${e.color}`;
    b.append(dot, el("span", null, e.label));

    if (e.submenu) {
      b.classList.add("has-sub");
      b.append(el("span", "ex-menu-arrow", "▸"));
      b.addEventListener("mouseenter", () => {
        clearTimeout(subTimer);
        subTimer = setTimeout(() => openSub(b, e.submenu), 120);
      });
      b.addEventListener("click", () => {
        clearTimeout(subTimer);
        openSub(b, e.submenu);
      });
    } else {
      b.addEventListener("mouseenter", () => {
        clearTimeout(subTimer);
        if (popupSub && !m.classList.contains("ex-submenu"))
          subTimer = setTimeout(closeSub, 120);
      });
      b.addEventListener("click", () => {
        closePopup();
        if (e.run) e.run();
      });
    }
    m.appendChild(b);
  }
}

export function showPopup(entries, { x = 0, y = 0, anchor = null } = {}) {
  closePopup();
  const m = el("div", "ex-menu");
  fillMenu(m, entries);
  document.body.appendChild(m);
  popup = m;
  popupAnchor = anchor;

  let left = x,
    top = y;
  if (anchor) {
    const r = anchor.getBoundingClientRect();
    left = r.left;
    top = r.bottom + 2;
    if (top + m.offsetHeight > innerHeight)
      top = Math.max(4, r.top - m.offsetHeight - 2);
  } else if (top + m.offsetHeight > innerHeight) {
    top = Math.max(4, innerHeight - m.offsetHeight - 4);
  }
  m.style.top = top + "px";
  m.style.left =
    Math.max(4, Math.min(left, innerWidth - m.offsetWidth - 4)) + "px";
  document.addEventListener("mousedown", popupOutside, true);
  document.addEventListener("keydown", popupKey, true);
}