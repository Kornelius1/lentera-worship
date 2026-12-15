const timers = new WeakMap();
const BAR_MS = 400;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const ICONS = {
  done: '<svg class="bf-ico" viewBox="0 0 16 16"><path d="M3 8.5l3.2 3.2L13 5"/></svg>',
  error:
    '<svg class="bf-ico" viewBox="0 0 16 16"><path d="M4 4l8 8M12 4l-8 8"/></svg>',
};

function setup(btn) {
  if (btn.dataset.bf) return;
  btn.dataset.bf = "1";
  const label = document.createElement("span");
  label.className = "bf-label";
  label.textContent = btn.textContent;
  const status = document.createElement("span");
  status.className = "bf-status";
  status.setAttribute("aria-hidden", "true");
  const bar = document.createElement("span");
  bar.className = "bf-bar";
  btn.replaceChildren(label, status, bar);
}

export async function runBtn(btn, task, doneText = "Done", onError) {
  if (btn.dataset.state === "busy") return;
  setup(btn);
  clearTimeout(timers.get(btn));

  const status = btn.querySelector(".bf-status");
  btn.style.minWidth = `${btn.offsetWidth}px`;
  btn.style.setProperty("--bf-ms", `${BAR_MS}ms`);
  btn.removeAttribute("data-state");
  void btn.offsetWidth;
  btn.dataset.state = "busy";

  let ok = true;
  const wait = sleep(BAR_MS);
  try {
    await task();
  } catch (err) {
    ok = false;
    console.error(err);
    onError?.(err);
  }
  await wait;

  status.innerHTML = "";
  status.insertAdjacentHTML("beforeend", ok ? ICONS.done : ICONS.error);
  const t = document.createElement("span");
  t.textContent = ok ? doneText : "Failed";
  status.append(t);
  btn.dataset.state = ok ? "done" : "error";

  timers.set(
    btn,
    setTimeout(() => {
      btn.removeAttribute("data-state");
      btn.style.minWidth = "";
    }, 1500),
  );
}

export async function pulseBtn(btn, task, doneText = "Done", onError) {
  setup(btn);
  clearTimeout(timers.get(btn));

  const status = btn.querySelector(".bf-status");
  btn.style.minWidth = `${btn.offsetWidth}px`;

  let ok = true;
  try {
    await task();
  } catch (err) {
    ok = false;
    console.error(err);
    onError?.(err);
  }

  const text = document.createElement("span");
  text.textContent = ok ? doneText : "Failed";
  status.replaceChildren(text);

  btn.removeAttribute("data-state");
  void btn.offsetWidth;
  btn.dataset.state = ok ? "pulse" : "error";

  timers.set(
    btn,
    setTimeout(() => {
      btn.removeAttribute("data-state");
      btn.style.minWidth = "";
    }, 900),
  );
}
