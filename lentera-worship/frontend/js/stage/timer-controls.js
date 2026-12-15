import {
  stageTimerStart,
  stageTimerToggle,
  stageTimerClear,
  getStageTimer,
  onStageTimer,
} from "./stage-bridge.js";

const fmt = (ms) => {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const mm = String(Math.floor(s / 60)).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return `${mm}:${ss}`;
};

const phaseOf = (t) => {
  if (!t) return "idle";
  if (!t.running) return "paused";
  return t.endAt > Date.now() ? "running" : "idle";
};

function el(tag, cls, text) {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text != null) n.textContent = text;
  return n;
}

export function buildTimerControls(btnClass) {
  let amount = 5;
  let unit = "min";
  let tick = null;

  const root = el("div", "scr-timer");
  const rowTop = el("div", "tm-row");
  const rowBtns = el("div", "tm-row tm-btns");
  const display = el("span", "tm-display", "00:00");

  const input = el("input");
  input.type = "number";
  input.min = "1";
  input.max = "600";
  input.value = String(amount);
  input.setAttribute("aria-label", "Duration");

  const unitSel = el("select");
  unitSel.setAttribute("aria-label", "Unit");
  unitSel.append(new Option("Minutes", "min"), new Option("Seconds", "sec"));

  const clamp = () => {
    const max = unit === "min" ? 600 : 3600;
    amount = Math.min(max, Math.max(1, Number(input.value) || 1));
    input.value = String(amount);
    input.max = String(max);
  };
  input.addEventListener("change", clamp);
  unitSel.addEventListener("change", () => {
    unit = unitSel.value;
    clamp();
  });

  const startBtn = el("button", btnClass, "Start");
  const toggleBtn = el("button", btnClass, "Pause");
  const clearBtn = el("button", btnClass, "Clear");
  for (const b of [startBtn, toggleBtn, clearBtn]) b.type = "button";

  startBtn.addEventListener("click", () =>
    stageTimerStart(unit === "min" ? amount * 60 : amount),
  );
  toggleBtn.addEventListener("click", () => stageTimerToggle());
  clearBtn.addEventListener("click", () => stageTimerClear());

  function render() {
    clearInterval(tick);
    const t = getStageTimer();
    const phase = phaseOf(t);
    display.dataset.phase = phase;
    toggleBtn.disabled = phase === "idle";
    clearBtn.disabled = phase === "idle";
    toggleBtn.textContent = phase === "paused" ? "Resume" : "Pause";
    startBtn.textContent = phase === "idle" ? "Start" : "Restart";

    if (phase === "running") {
      const update = () => {
        display.textContent = fmt(t.endAt - Date.now());
        if (t.endAt <= Date.now()) render();
      };
      update();
      tick = setInterval(update, 250);
    } else {
      display.textContent = phase === "paused" ? fmt(t.left) : "00:00";
    }
  }

  onStageTimer(render);
  render();

  rowTop.append(input, unitSel, display);
  rowBtns.append(startBtn, toggleBtn, clearBtn);
  root.append(rowTop, rowBtns);
  return root;
}
