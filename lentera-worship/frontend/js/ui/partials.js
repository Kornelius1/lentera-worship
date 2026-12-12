export async function loadDialog(id, path) {
  const existing = document.getElementById(id);
  if (existing) return existing;
  const res = await fetch(path);
  if (!res.ok) throw new Error(`Gagal memuat ${path}: ${res.status}`);
  const html = await res.text();
  document.body.insertAdjacentHTML("beforeend", html);
  const dlg = document.getElementById(id);
  if (!dlg) throw new Error(`${path} tidak berisi elemen #${id}`);
  return dlg;
}
