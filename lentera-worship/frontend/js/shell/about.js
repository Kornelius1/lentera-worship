import { loadDialog } from "../ui/partials.js";

const { invoke } = window.__TAURI__.core;

let ndiEnabled = false;

document.addEventListener("click", (e) => {
  if (!e.target.closest("[data-ndi-link]")) return;
  e.preventDefault();
  invoke("ndi_open_download").catch(console.error);
});

invoke("ndi_status")
  .then((s) => {
    ndiEnabled = !!s.enabled;
    document.querySelectorAll("[data-ndi-only]").forEach((el) => {
      el.hidden = !ndiEnabled;
    });
  })
  .catch(console.error);

export async function openAbout() {
  const dlg = await loadDialog("about-dlg", "partials/dialogs/about-dlg.html");
  dlg.querySelectorAll("[data-ndi-only]").forEach((el) => {
    el.hidden = !ndiEnabled;
  });
  try {
    document.getElementById("about-ver").textContent =
      await window.__TAURI__.app.getVersion();
  } catch {}
  dlg.showModal();
}
