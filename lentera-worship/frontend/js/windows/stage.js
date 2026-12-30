const SR = window.SlideRenderer;
const root = document.getElementById("root");
const myId = new URLSearchParams(location.search).get("id");
const two = (n) => String(n).padStart(2, "0");

let layout = null;
let data = { current: null, next: null };
let msg = "";
let t0 = Date.now();
let slots = [];
let timer = null;

function remainingMs() {
  if (!timer) return null;
  return timer.running ? timer.endAt - Date.now() : timer.left;
}

function paintCountdown(node) {
  const ms = remainingMs();
  if (ms === null) {
    node.textContent = "";
    return;
  }
  const total = Math.ceil(ms / 1000);
  const a = Math.abs(total);
  node.textContent = `${total < 0 ? "-" : ""}${two(Math.floor(a / 60))}:${two(a % 60)}`;
  node.style.color = ms <= 0 ? "#ff5252" : ms <= 60000 ? "#ffd54f" : "#fff";
  const blink = ms <= 0 && timer.running && Math.floor(Date.now() / 500) % 2;
  node.style.opacity = blink ? "0.35" : "1";
}

function fitText(node, text, fs) {
  node._text = text;
  const maxPx = (fs || 5) * (window.innerHeight / 100);
  const key = `${text}|${maxPx}|${node.clientWidth}x${node.clientHeight}`;
  if (node._key === key) return;
  node._key = key;
  let inner = node.firstElementChild;
  if (!inner) {
    inner = document.createElement("div");
    inner.className = "fit";
    node.append(inner);
  }
  inner.textContent = text;
  const limit = node.clientHeight;
  let lo = 8;
  let hi = Math.max(8, Math.floor(maxPx));
  inner.style.fontSize = hi + "px";
  if (inner.offsetHeight <= limit) return;
  while (hi - lo > 1) {
    const mid = Math.floor((lo + hi) / 2);
    inner.style.fontSize = mid + "px";
    if (inner.offsetHeight <= limit) lo = mid;
    else hi = mid;
  }
  inner.style.fontSize = lo + "px";
}

function refit() {
  for (const sl of slots) {
    if (sl.t === "cur-text" || sl.t === "next-text") {
      fitText(sl.node, sl.node._text || "", sl.fs);
    }
  }
}

window.addEventListener("resize", refit);

function textOf(p) {
  if (!p) return "";
  if (p.stageText && p.stageText.trim() !== "") return p.stageText;
  return (p.layers || [])
    .filter((l) => l.kind === "text")
    .sort((a, b) => (a.z ?? 0) - (b.z ?? 0))
    .map((l) =>
      Array.isArray(l.runs) && l.runs.length
        ? l.runs.map((r) => r.text).join("")
        : l.text || "",
    )
    .filter((s) => s.trim() !== "")
    .join("\n");
}

function thumb(host, payload) {
  if (!payload || !(payload.layers || []).length) {
    host.replaceChildren();
    host._bg = null;
    host._stage = null;
    host._olds = [];
    return;
  }
  SR.renderThumbnail(host, payload, {});
}

function build() {
  root.replaceChildren();
  slots = [];
  if (!layout) return;
  for (const f of layout.fields) {
    const box = document.createElement("div");
    box.className = "field";
    box.style.left = f.x + "%";
    box.style.top = f.y + "%";
    box.style.width = f.w + "%";
    box.style.height = f.h + "%";
    if (f.fs) box.style.fontSize = f.fs + "vh";
    if (f.align) box.style.textAlign = f.align;
    if (f.label) {
      const l = document.createElement("div");
      l.className = "lbl";
      l.textContent = f.label;
      box.append(l);
    }
    const body = document.createElement("div");
    body.className = "body";
    let node = body;
    if (f.t === "cur-thumb" || f.t === "next-thumb") {
      node = document.createElement("div");
      node.className = "host";
      body.append(node);
    } else if (f.t === "cur-text" || f.t === "next-text") {
      node = document.createElement("div");
      node.className = "txt" + (f.dim ? " dim" : "");
      body.append(node);
    } else if (f.t === "message") {
      node = document.createElement("div");
      node.className = "msg";
      body.append(node);
    }
    box.append(body);
    root.append(box);
    slots.push({ t: f.t, node, fs: f.fs });
  }
  paint();
}

function paint() {
  const d = new Date();
  const s = Math.floor((Date.now() - t0) / 1000);
  for (const sl of slots) {
    switch (sl.t) {
      case "cur-thumb":
        thumb(sl.node, data.current);
        break;
      case "next-thumb":
        thumb(sl.node, data.next);
        break;
      case "cur-text":
        fitText(sl.node, textOf(data.current), sl.fs);
        break;
      case "next-text":
        fitText(sl.node, textOf(data.next), sl.fs);
        break;
      case "countdown":
        paintCountdown(sl.node);
        break;
      case "message":
        sl.node.textContent = msg;
        break;
      case "clock":
        sl.node.textContent = `${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
        break;
      case "elapsed":
        sl.node.textContent = `${two(Math.floor(s / 60))}:${two(s % 60)}`;
        break;
    }
  }
}

function tickClock() {
  const d = new Date();
  const s = Math.floor((Date.now() - t0) / 1000);
  for (const sl of slots) {
    if (sl.t === "clock") {
      sl.node.textContent = `${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
    } else if (sl.t === "elapsed") {
      sl.node.textContent = `${two(Math.floor(s / 60))}:${two(s % 60)}`;
    } else if (sl.t === "countdown") {
      paintCountdown(sl.node);
    }
  }
}
setInterval(tickClock, 250);

(async () => {
  const ev = window.__TAURI__.event;
  await ev.listen("stage-layout", (e) => {
    if (e.payload.id !== myId) return;
    layout = e.payload.layout;
    build();
  });
  await ev.listen("stage-update", (e) => {
    t0 = Date.now();
    data = e.payload;
    paint();
  });
  await ev.listen("message-event", (e) => {
    const m = e.payload;
    msg = m && m.visible ? m.text || "" : "";
    paint();
  });
  await ev.listen("stage-timer", (e) => {
    timer = e.payload || null;
    tickClock();
  });
  await ev.emit("stage-ready", { id: myId });
})();
