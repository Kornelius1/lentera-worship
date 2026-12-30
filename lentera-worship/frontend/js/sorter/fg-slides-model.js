import { buildMediaLayer } from "./fg-slides-media-layer.js";
import { itemName } from "../core/store.js";

export function createBlankSlide(slideNumber = 1) {
  return {
    slide_number: slideNumber,
    group_name: null,
    group_color: null,
    content: "",
    layers: [],
  };
}

export function itemToSlide(it, g, n) {
  const orig = it.kind === "slide" ? it.slide : null;
  const fromBundle = orig && it.origin === "bundle";
  return {
    ...createBlankSlide(n),
    ...(fromBundle ? { slide_width: 1366, slide_height: 768 } : null),
    ...(orig || {}),
    slide_number: n,
    folder_name: g.name,
    tag: it.tag ?? null,
    groupId: g.id,
    itemId: it.id,
    label: itemName(it),
    stageText: it.slide?.stageText ?? "",
    layers:
      it.kind === "slide"
        ? structuredClone(orig?.layers ?? [])
        : [buildMediaLayer(it)].filter(Boolean),
  };
}
