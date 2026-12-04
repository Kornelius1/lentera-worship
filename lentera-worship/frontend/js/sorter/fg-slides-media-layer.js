export function buildMediaLayer(it) {
  const mediaSrc = it.src || it.path || null;
  if (it.kind !== "input" && !mediaSrc) return null;
  return {
    kind: it.kind,
    z: 0,
    rect: { x: 0, y: 0, w: 100, h: 100 },
    rotation: 0,
    opacity: it.opacity ?? 1,
    path: it.kind === "input" ? null : mediaSrc,
    src: it.kind === "input" ? null : mediaSrc,
    input: it.kind === "input" ? { ...it.input } : undefined,
    status: "OK",
    inner: null,
    scale: it.scale === "fit" ? "SCALE_BEHAVIOR_FIT" : "SCALE_BEHAVIOR_FILL",
    muted: it.mute ?? true,
    looped: it.loop ?? true,
    stop_on_clear: null,
    color: null,
    text: null,
  };
}