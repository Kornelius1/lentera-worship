async function writeClipboard(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.append(ta);
    ta.select();
    const ok = document.execCommand("copy");
    ta.remove();
    return ok;
  }
}

export function copyButton(getText, label = "Copy") {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "copy-btn";
  b.title = label;
  b.setAttribute("aria-label", label);
  b.innerHTML = '<i class="fa-solid fa-copy"></i>';
  let timer = 0;
  b.addEventListener("click", async () => {
    const text = String(getText() ?? "");
    if (!text) return;
    const ok = await writeClipboard(text);
    const icon = b.firstElementChild;
    icon.className = ok ? "fa-solid fa-check" : "fa-solid fa-xmark";
    clearTimeout(timer);
    timer = setTimeout(() => {
      icon.className = "fa-solid fa-copy";
    }, 1200);
  });
  return b;
}
