const setFill = (el) => {
  const min = parseFloat(el.min) || 0;
  const max = parseFloat(el.max) || 100;
  const pct = max > min ? ((el.value - min) / (max - min)) * 100 : 0;
  el.style.setProperty("--fill", pct + "%");
};

export const fillAll = (root = document) =>
  root.querySelectorAll('input[type="range"]').forEach(setFill);

export function initSliders() {
  document.addEventListener("input", (e) => {
    if (e.target.matches('input[type="range"]')) setFill(e.target);
  });
  document.addEventListener("change", (e) => {
    if (e.target.matches('input[type="range"]')) setFill(e.target);
  });
  window.fillSliders = fillAll;

  let fillQueued = false;
  new MutationObserver(() => {
    if (fillQueued) return;
    fillQueued = true;
    requestAnimationFrame(() => {
      fillQueued = false;
      fillAll();
    });
  }).observe(document.body, { childList: true, subtree: true });

  fillAll();
}