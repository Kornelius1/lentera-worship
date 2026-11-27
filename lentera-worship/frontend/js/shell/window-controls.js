export function initWindowControls() {
  const win = window.__TAURI__.window.getCurrentWindow();
  const maxBtn = document.getElementById("win-max");
  document.getElementById("win-min").onclick = () => win.minimize();
  maxBtn.onclick = () => win.toggleMaximize();
  document.getElementById("win-close").onclick = () => win.close();
  const syncMax = async () =>
    maxBtn.classList.toggle("maxed", await win.isMaximized());

  let wasMax = false;
  window.addEventListener("keydown", async (e) => {
    if (e.key !== "F11") return;
    e.preventDefault();
    if (await win.isFullscreen()) {
      await win.setFullscreen(false);
      if (wasMax) await win.maximize();
    } else {
      wasMax = await win.isMaximized();
      if (wasMax) await win.unmaximize();
      await win.setFullscreen(true);
    }
  });

  window.addEventListener("resize", syncMax);
  syncMax();
}