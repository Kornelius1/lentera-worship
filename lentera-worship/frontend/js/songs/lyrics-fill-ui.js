import { state } from "../core/state.js";
import { emit, on } from "../core/bus.js";
import { setStatus } from "../core/utils.js";
import { emitPayload, toPayload } from "../stage/audience.js";
import { parseLyrics, matchSlides, orderSlides } from "./lyrics-fill.js";

const mk = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

const eligible = () => state.slides.some((s) => s.itemId && s.groupId);

function syncButton() {
  const b = document.getElementById("tb-fill-stage");
  if (!b) return;
  const ok = eligible();
  b.disabled = !ok;
  b.title = ok
    ? "Fill stage text from lyrics"
    : "Open a group that contains slides first";
}

function insertSplit(ta) {
  const pos = ta.selectionStart;
  const before = ta.value.slice(0, pos);
  const after = ta.value.slice(ta.selectionEnd);
  const lead = before === "" || before.endsWith("\n") ? "" : "\n";
  const tail = after.startsWith("\n") ? "" : "\n";
  ta.focus();
  const ok = document.execCommand("insertText", false, `${lead}---${tail}`);
  if (!ok) {
    ta.setRangeText(`${lead}---${tail}`, pos, ta.selectionEnd, "end");
    ta.dispatchEvent(new Event("input"));
  }
}

function applyRows(rows) {
  let n = 0;
  for (const r of rows) {
    if (r.text == null) continue;
    const slide = state.slides[r.index];
    if (!slide) continue;
    slide.stageText = r.text;
    emit("slide:stage-text", {
      index: r.index,
      itemId: slide.itemId,
      groupId: slide.groupId,
      text: r.text,
    });
    if (state.liveIndex === r.index && !state.blanked) {
      emitPayload(toPayload(slide));
    }
    n++;
  }
  return n;
}

function openDialog() {
  const body = mk("textarea", "song-body");
  body.placeholder =
    "Fills the stage display text of this group's slides from your lyrics.\n\n" +
    "1. Paste the lyrics here.\n" +
    "2. Name each section to match the slide tag, e.g. [Verse 1] or [Chorus].\n" +
    "3. To divide a section across slides, click the scissors icon beside a line.\n" +
    "4. Click Apply.";
  const split = mk("button", "cf-btn", "Split here (---)");
  split.type = "button";
  split.title = "Insert a clip separator at the cursor";

  body.wrap = "off";
  split.innerHTML = '<i class="fa-solid fa-scissors"></i>';
  split.className = "cf-btn song-split";
  split.tabIndex = -1;
  split.hidden = true;
  const wrap = mk("div", "song-wrap");
  wrap.append(body, split);
  const ctx = document.createElement("canvas").getContext("2d");

  const placeSplit = () => {
    const css = getComputedStyle(body);
    const lineHeight = parseFloat(css.lineHeight);
    const lines = body.value.split("\n");
    const line =
      body.value.slice(0, body.selectionStart).split("\n").length - 1;
    const text = lines[line];
    ctx.font = `${css.fontStyle} ${css.fontWeight} ${css.fontSize} ${css.fontFamily}`;
    const top = parseFloat(css.paddingTop) + line * lineHeight - body.scrollTop;
    const left =
      parseFloat(css.paddingLeft) +
      ctx.measureText(text).width +
      8 -
      body.scrollLeft;
    split.hidden =
      document.activeElement !== body ||
      !text.trim() ||
      text.trim() === "---" ||
      top < 0 ||
      top + lineHeight > body.clientHeight;
    split.style.top = `${body.clientTop + top + lineHeight / 2}px`;
    split.style.left = `${Math.max(4, Math.min(left, body.clientWidth - 28))}px`;
  };
  for (const type of ["focus", "blur", "input", "scroll", "selectionchange"])
    body.addEventListener(type, placeSplit);
  split.addEventListener("mousedown", (e) => {
    e.preventDefault();
    const next = body.value.indexOf("\n", body.selectionStart);
    const end = next < 0 ? body.value.length : next;
    body.setSelectionRange(end, end);
  });

  const cancel = mk("button", "cf-btn", "Cancel");
  const ok = mk("button", "cf-btn", "Apply");
  const btns = mk("div", "cf-btns");
  btns.append(cancel, ok);
  const box = mk("div", "cf-box song-box");
  box.append(mk("div", "cf-title", "Fill stage text from lyrics"), wrap, btns);
  const overlay = mk("div", "cf-overlay");
  overlay.appendChild(box);
  document.body.appendChild(overlay);

  const finish = () => {
    document.removeEventListener("keydown", onKey, true);
    overlay.remove();
  };
  const onKey = (e) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      finish();
    }
  };
  split.addEventListener("click", () => insertSplit(body));
  cancel.addEventListener("click", finish);
  ok.addEventListener("click", () => {
    const sections = parseLyrics(body.value);
    if (!sections.length) return setStatus("Paste the lyrics first.");
    const { slides, fallback } = orderSlides(
      state.slides.filter((s) => s.itemId && s.groupId),
    );
    const matches = matchSlides(slides, sections);
    const rows = matches.map((m, i) => ({
      index: state.slides.indexOf(slides[i]),
      text: m.text,
    }));
    const warned = matches.filter((m) => m.warn).length;
    const n = applyRows(rows);
    finish();
    setStatus(
      (n ? `Stage text filled on ${n} slides.` : "No slides were changed.") +
        (fallback.length
          ? ` Library order used for: ${fallback.join(", ")}.`
          : "") +
        (warned
          ? ` ${warned} slides may be misaligned: the number of parts differs from the number of slides with the same tag.`
          : ""),
    );
  });
  overlay.addEventListener("mousedown", (e) => {
    if (e.target === overlay) finish();
  });
  document.addEventListener("keydown", onKey, true);
  body.focus();
}

document.addEventListener("click", (e) => {
  if (!e.target.closest?.("#tb-fill-stage")) return;
  if (!eligible()) return setStatus("Open a group that contains slides first.");
  openDialog();
});

on("slides:loaded", syncButton);
syncButton();
