export async function loadDialog(id, path) {
  const existing = document.getElementById(id);
  if (existing) return existing;
  const res = await fetch(path);
  const html = await res.text();
  document.body.insertAdjacentHTML("beforeend", html);
  return document.getElementById(id);
}