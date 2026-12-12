async function include(root) {
  const nodes = [...root.querySelectorAll("include[src]")];
  await Promise.all(
    nodes.map(async (node) => {
      const src = node.getAttribute("src");
      const res = await fetch(src);
      if (!res.ok) throw new Error(`Gagal memuat ${src}: ${res.status}`);
      let html = await res.text();
      for (const { name, value } of node.attributes) {
        html = html.replaceAll(`{{${name}}}`, value);
      }
      const tpl = document.createElement("template");
      tpl.innerHTML = html;
      await include(tpl.content);
      node.replaceWith(tpl.content);
    }),
  );
}

await include(document);
await import("./main.js");
