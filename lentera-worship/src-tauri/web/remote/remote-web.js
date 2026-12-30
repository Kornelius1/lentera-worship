const KEY = "lentera-remote-token";
const $ = (id) => document.getElementById(id);
const list = $("list");
const status = $("status");
const blankBtn = $("blank");
const clearBtn = $("clear");
const gate = $("gate");
const gateForm = $("gate-form");
const gatePin = $("gate-pin");
const gateErr = $("gate-err");
const navSlides = $("nav-slides");
const panes = {
  live: $("live"),
  props: $("proppane"),
  msg: $("msgpane"),
};
const tabButtons = [...document.querySelectorAll("#tabs button")];
const presets = $("presets");
const msgForm = $("msg-form");
const msgText = $("msg-text");
const msgNote = $("msg-note");
const msgHide = $("msg-hide");
const MSG_NOTES = {
  202: "Sent. Waiting for operator approval.",
  400: "Invalid text (max. 120 characters).",
  403: "This feature is turned off in the app.",
  429: "Wait a few seconds before sending again.",
};

let token = "";
let es = null;
let lastActive = -2;

let lockTimer = null;

function setGateLocked(locked) {
  for (const el of gateForm.elements) el.disabled = locked;
}

function stopCountdown() {
  clearInterval(lockTimer);
  lockTimer = null;
  setGateLocked(false);
}

function startCountdown(seconds) {
  askPin("");
  const until = Date.now() + seconds * 1000;
  const tick = () => {
    const left = Math.ceil((until - Date.now()) / 1000);
    if (left <= 0) {
      stopCountdown();
      gateErr.textContent = "You can try again now";
      gatePin.focus();
      return;
    }
    gateErr.textContent = `Too many attempts. Try again in ${left} ${left === 1 ? "second" : "seconds"}`;
  };
  setGateLocked(true);
  lockTimer = setInterval(tick, 250);
  tick();
}

function setStatus(text, kind) {
  status.textContent = text;
  status.className = kind || "";
}

function showTab(name) {
  for (const k of Object.keys(panes)) panes[k].hidden = k !== name;
  navSlides.hidden = name !== "live";
  for (const b of tabButtons) b.classList.toggle("on", b.dataset.tab === name);
}

async function send(action, value, text) {
  let r;
  try {
    r = await fetch("/api/action", {
      method: "POST",
      headers: { "content-type": "application/json", "x-token": token },
      body: JSON.stringify({ action, value, text }),
    });
  } catch {
    return 0;
  }
  if (r.status === 401) askPin("Session expired, enter the PIN again");
  return r.status;
}

function card(label, number, cls, onClick) {
  const b = document.createElement("button");
  b.className = "card" + (cls ? " " + cls : "");
  if (number != null) {
    const n = document.createElement("span");
    n.className = "num";
    n.textContent = number;
    b.append(n);
  }
  const t = document.createElement("div");
  t.className = "txt";
  t.textContent = label;
  b.append(t);
  b.onclick = onClick;
  return b;
}

function chip(label, cls, onClick) {
  const b = document.createElement("button");
  b.className = "chip" + (cls ? " " + cls : "");
  b.textContent = label;
  b.onclick = onClick;
  return b;
}

function renderSlides(s) {
  list.replaceChildren(
    ...s.slides.map((x, i) => {
      const cls = [
        i === s.active ? "active" : "",
        i === s.live && !s.blanked ? "live" : "",
      ]
        .filter(Boolean)
        .join(" ");
      return card(x.label, x.n, cls, () => send("goto", i));
    }),
  );
  blankBtn.classList.toggle("on", s.blanked);
  blankBtn.textContent = s.blanked ? "Show Foreground" : "Hide Foreground";
  clearBtn.classList.toggle("on", s.clear);
  clearBtn.textContent = s.clear ? "Show Background" : "Hide Background";
  if (s.active !== lastActive) {
    lastActive = s.active;
    list.children[s.active]?.scrollIntoView({ block: "nearest" });
  }
}

function renderBg(s) {
  const items = (s.bgs || []).map((x, i) =>
    chip(x.label || "Background " + (i + 1), x.on ? "live" : "", () =>
      send("bg", i),
    ),
  );
  $("bgstrip").replaceChildren(...items);
}

function renderProps(s) {
  $("propgrid").replaceChildren(
    ...(s.props || []).map((x, i) =>
      card(x.label || "", i + 1, x.on ? "on" : "", () => send("prop", i)),
    ),
  );
}

function renderMessage(s) {
  const m = s.msg || {};
  const quick = s.quick || [];
  presets.hidden = !m.preset || quick.length === 0;
  presets.replaceChildren(
    ...quick.map((t, i) => card(t, null, "", () => send("msg_preset", i))),
  );
  msgForm.hidden = !m.free;
  msgHide.classList.toggle("on", !!m.on);
  if (!m.preset && !m.free) {
    msgNote.textContent = "Remote messages are turned off in the app.";
  } else if (msgNote.textContent.startsWith("Remote messages")) {
    msgNote.textContent = "";
  }
}

function render(s) {
  renderSlides(s);
  renderBg(s);
  renderProps(s);
  renderMessage(s);
}

function askPin(message) {
  stopCountdown();
  if (es) {
    es.close();
    es = null;
  }
  token = "";
  sessionStorage.removeItem(KEY);
  setStatus("Not connected", "bad");
  gateErr.textContent = message || "";
  gatePin.value = "";
  gate.hidden = false;
  gatePin.focus();
}

async function probe(t) {
  try {
    const r = await fetch("/api/events?t=" + encodeURIComponent(t));
    r.body?.cancel();
    return r.status;
  } catch {
    return 0;
  }
}

function stream() {
  es = new EventSource("/api/events?t=" + encodeURIComponent(token));
  es.onmessage = (e) => {
    setStatus("Connected", "ok");
    render(JSON.parse(e.data));
  };
  es.onerror = () => {
    setStatus("Disconnected", "bad");
    es.close();
    es = null;
    setTimeout(resume, 2000);
  };
}

async function resume() {
  if (es || !token) return;
  const code = await probe(token);
  if (code === 401) askPin("Session expired, enter the PIN again");
  else if (code === 200) stream();
  else setTimeout(resume, 2000);
}

async function login(pin) {
  setStatus("Connecting...", "");
  let r;
  try {
    r = await fetch("/api/login", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ pin }),
    });
  } catch {
    askPin("Can't reach the app");
    return;
  }
  if (r.status === 429) {
    startCountdown(parseInt(r.headers.get("retry-after"), 10) || 30);
    return;
  }
  if (r.status === 401) {
    askPin("Wrong PIN");
    return;
  }
  if (!r.ok) {
    askPin("Sign-in failed");
    return;
  }
  token = (await r.json()).token;
  sessionStorage.setItem(KEY, token);
  gate.hidden = true;
  stream();
}

async function restore(t) {
  const code = await probe(t);
  if (code !== 200) {
    askPin("");
    return;
  }
  token = t;
  gate.hidden = true;
  stream();
}

gateForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const v = gatePin.value.trim();
  if (v) login(v);
});

msgForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  const t = msgText.value.trim();
  if (!t) return;
  const code = await send("msg_text", undefined, t);
  msgNote.textContent = MSG_NOTES[code] || "Failed to send";
  if (code === 202) msgText.value = "";
});

for (const b of tabButtons)
  b.addEventListener("click", () => showTab(b.dataset.tab));

$("prev").onclick = () => send("prev");
$("next").onclick = () => send("next");
blankBtn.onclick = () => send("blank");
clearBtn.onclick = () => send("clear");
$("clearall").onclick = () => send("clearall");
$("prop-clear").onclick = () => send("prop_clear");
msgHide.onclick = () => send("msg_hide");

showTab("live");
const fromUrl = new URLSearchParams(location.search).get("pin");
if (fromUrl) history.replaceState(null, "", location.pathname);
const saved = sessionStorage.getItem(KEY);
if (fromUrl) login(fromUrl);
else if (saved) restore(saved);
else askPin("");
