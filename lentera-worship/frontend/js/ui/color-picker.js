let lastX = 0;
let lastY = 0;
document.addEventListener(
  "pointerdown",
  (e) => {
    lastX = e.clientX;
    lastY = e.clientY;
  },
  true,
);

function placeNear(dlg) {
  Object.assign(dlg.style, {
    position: "fixed",
    inset: "auto",
    margin: "0",
    transform: "none",
    translate: "none",
  });
  const w = dlg.offsetWidth;
  const h = dlg.offsetHeight;
  const left = lastX + w <= innerWidth ? lastX : lastX - w;
  const top = lastY + h <= innerHeight ? lastY : lastY - h;
  dlg.style.left = `${Math.max(0, left)}px`;
  dlg.style.top = `${Math.max(0, top)}px`;
}

function hsvToHex(h, s, v) {
  const f = (n) => {
    const k = (n + h / 60) % 6;
    const c = v - v * s * Math.max(0, Math.min(k, 4 - k, 1));
    return Math.round(c * 255)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${f(5)}${f(3)}${f(1)}`;
}

function hexToHsv(hex) {
  const [r, g, b] = [1, 3, 5].map(
    (i) => parseInt(hex.slice(i, i + 2), 16) / 255,
  );
  const v = Math.max(r, g, b);
  const d = v - Math.min(r, g, b);
  let h = 0;
  if (d) {
    if (v === r) h = ((g - b) / d + 6) % 6;
    else if (v === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
  }
  return [h * 60, v ? d / v : 0, v];
}

function openPicker(input) {
  const dlg = document.createElement("dialog");
  dlg.className = "cp";
  dlg.innerHTML = `
    <form method="dialog">
      <div class="cp-area"><div class="cp-dot"></div></div>
      <input type="range" class="cp-hue" min="0" max="359">
      <div class="cp-row"><div class="cp-prev"></div><input class="cp-hex" maxlength="7" spellcheck="false"></div>
      <div class="cp-row cp-act">
        <button type="button" class="cp-cancel">Cancel</button>
        <button class="cp-ok" value="ok">OK</button>
      </div>
    </form>`;
  const q = (s) => dlg.querySelector(s);
  const area = q(".cp-area");
  const hue = q(".cp-hue");
  const hex = q(".cp-hex");
  let [h, s, v] = hexToHsv(input.value);

  const paint = (keepText) => {
    const c = hsvToHex(h, s, v);
    area.style.background = `linear-gradient(to top,#000,transparent),linear-gradient(to right,#fff,hsl(${h},100%,50%))`;
    q(".cp-dot").style.left = `${s * 100}%`;
    q(".cp-dot").style.top = `${(1 - v) * 100}%`;
    q(".cp-prev").style.background = c;
    hue.value = h;
    if (!keepText) hex.value = c;
  };

  const move = (e) => {
    const r = area.getBoundingClientRect();
    s = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    v = 1 - Math.min(1, Math.max(0, (e.clientY - r.top) / r.height));
    paint();
  };

  area.addEventListener("pointerdown", (e) => {
    area.setPointerCapture(e.pointerId);
    move(e);
  });
  area.addEventListener("pointermove", (e) => {
    if (area.hasPointerCapture(e.pointerId)) move(e);
  });
  hue.addEventListener("input", () => {
    h = Number(hue.value);
    paint();
  });
  hex.addEventListener("input", () => {
    if (!/^#[0-9a-f]{6}$/i.test(hex.value)) return;
    [h, s, v] = hexToHsv(hex.value);
    paint(true);
  });
  q(".cp-cancel").addEventListener("click", () => dlg.close());
  dlg.addEventListener("keydown", (e) => e.stopPropagation());
  dlg.addEventListener("close", () => {
    if (dlg.returnValue === "ok") {
      input.value = hsvToHex(h, s, v);
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
    }
    dlg.remove();
  });

  document.body.appendChild(dlg);
  paint();
  dlg.showModal();
  placeNear(dlg);
}

export function installColorPicker() {
  document.addEventListener(
    "click",
    (e) => {
      if (!e.target.matches?.('input[type="color"]')) return;
      e.preventDefault();
      openPicker(e.target);
    },
    true,
  );
}
