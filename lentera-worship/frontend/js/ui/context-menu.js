const ITEMS_TEXT = [
  ["Cut", "cut"],
  ["Copy", "copy"],
  ["Paste", "paste"],
  ["Select all", "selectAll"],
];

let menu = null;

function close() {
  menu?.remove();
  menu = null;
}

async function run(action, target) {
  close();
  if (target && typeof target.focus === "function") target.focus();
  if (action === "paste") {
    try {
      const text = await navigator.clipboard.readText();
      document.execCommand("insertText", false, text);
    } catch (err) {
      console.warn("Paste failed:", err);
    }
    return;
  }
  document.execCommand(action);
}

function build(items, x, y, target) {
  close();
  menu = document.createElement("div");
  menu.className = "app-ctx";
  for (const [label, action] of items) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.onclick = () => run(action, target);
    menu.append(b);
  }
  document.body.append(menu);
  const r = menu.getBoundingClientRect();
  menu.style.left = Math.min(x, innerWidth - r.width - 4) + "px";
  menu.style.top = Math.min(y, innerHeight - r.height - 4) + "px";
}

export function initContextMenu() {
  let isDev = false;
  window.__TAURI__?.core
    .invoke("is_dev")
    .then((v) => (isDev = v))
    .catch(() => {});

  window.addEventListener(
    "contextmenu",
    (e) => {
      if (isDev && e.shiftKey) e.stopImmediatePropagation();
    },
    true,
  );

  document.addEventListener("contextmenu", (e) => {
    if (e.defaultPrevented || isDev) return;
    e.preventDefault();
    const t = e.target;
    const editable =
      t.closest?.("input, textarea, [contenteditable='true']") ?? null;
    const hasSel = !!window.getSelection()?.toString();
    if (editable) {
      build(ITEMS_TEXT, e.clientX, e.clientY, editable);
    } else if (hasSel) {
      build([ITEMS_TEXT[1], ITEMS_TEXT[3]], e.clientX, e.clientY, null);
    } else {
      close();
    }
  });
  document.addEventListener("click", close);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") close();
  });
  window.addEventListener("blur", close);
}

// export function initContextMenu() {
//   document.addEventListener("contextmenu", (e) => {
//     if (e.defaultPrevented) return;
//     e.preventDefault();
//     const t = e.target;
//     const editable =
//       t.closest?.("input, textarea, [contenteditable='true']") ?? null;
//     const hasSel = !!window.getSelection()?.toString();
//     if (editable) {
//       build(ITEMS_TEXT, e.clientX, e.clientY, editable);
//     } else if (hasSel) {
//       build([ITEMS_TEXT[1], ITEMS_TEXT[3]], e.clientX, e.clientY, null);
//     } else {
//       close();
//     }
//   });
//   document.addEventListener("click", close);
//   document.addEventListener("keydown", (e) => {
//     if (e.key === "Escape") close();
//   });
//   window.addEventListener("blur", close);
// }

