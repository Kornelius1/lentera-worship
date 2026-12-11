const VALID = ["xl", "large", "medium", "small", "list", "tiles"];

export function initViewMenu({
  btn,
  menu,
  grid,
  key,
  cssVar,
  sizes,
  fallback = "small",
}) {
  if (!btn || !menu || !grid) return;
  const items = [...menu.querySelectorAll("[data-view]")];

  const apply = (view) => {
    grid.dataset.view = view;
    grid.style.setProperty(cssVar, (sizes[view] ?? sizes.medium) + "px");
    items.forEach((b) => {
      const on = b.dataset.view === view;
      b.setAttribute("aria-checked", String(on));
      b.querySelector(".ex-menu-dot").textContent = on ? "●" : "";
    });
    try {
      localStorage.setItem(key, view);
    } catch {}
    requestAnimationFrame(() =>
      grid.dispatchEvent(new CustomEvent("view:changed", { bubbles: true })),
    );
  };

  const close = () => {
    menu.hidden = true;
  };

  const place = () => {
    const r = btn.getBoundingClientRect();
    menu.style.top = r.bottom + 4 + "px";
    menu.style.left = "auto";
    menu.style.right = window.innerWidth - r.right + "px";
  };

  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    document
      .querySelectorAll(".view-menu")
      .forEach((m) => m !== menu && (m.hidden = true));
    if (menu.hidden) place();
    menu.hidden = !menu.hidden;
  });

  items.forEach((b) =>
    b.addEventListener("click", () => {
      apply(b.dataset.view);
      close();
    }),
  );

  document.addEventListener("click", close);
  window.addEventListener("resize", close);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") close();
  });

  let saved = fallback;
  try {
    saved = localStorage.getItem(key) || fallback;
  } catch {}
  apply(VALID.includes(saved) ? saved : fallback);
}
