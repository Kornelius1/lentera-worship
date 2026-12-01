import { setStatus } from "../core/utils.js";
import { ed, L, fireEd } from "./session.js";
import { isVideo } from "./fields.js";
import { renderPreview } from "./canvas.js";
import { push } from "./history.js";
import { buildView } from "./formatting-view.js";
import { nativeTestClip, nativeRestore } from "../stage/native-bridge.js";

let open = false;

export function openFormatting() {
  if (open) return;
  const l = ed.root && L()[ed.sel];
  if (!l || !isVideo(l)) return setStatus("Select a video layer first.");
  open = true;
  let tested = false;

  const v = buildView();
  v.sel.value = l.alpha_mode == null ? "" : String(l.alpha_mode);
  v.play.disabled = !l.path;
  document.body.appendChild(v.overlay);
  v.sel.focus();

  const finish = () => {
    document.removeEventListener("keydown", onKey, true);
    v.overlay.remove();
    open = false;
    if (tested) nativeRestore();
  };
  const onKey = (e) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    finish();
  };
  document.addEventListener("keydown", onKey, true);
  v.overlay.addEventListener("keydown", (e) => e.stopPropagation());
  v.overlay.addEventListener("mousedown", (e) => {
    if (e.target === v.overlay) finish();
  });
  v.play.addEventListener("click", async () => {
    if (!l.path) return;
    const mode = v.sel.value === "" ? null : Number(v.sel.value);
    try {
      tested = true;
      await nativeTestClip(l.path, mode);
    } catch (err) {
      setStatus(String(err));
    }
  });
  v.close.addEventListener("click", finish);
  v.ok.addEventListener("click", () => {
    l.alpha_mode = v.sel.value === "" ? null : Number(v.sel.value);
    fireEd("changed");
    renderPreview();
    push();
    finish();
  });
}
