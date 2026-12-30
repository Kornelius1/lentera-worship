export const PRESETS = {
  classic: {
    name: "Klasik (thumbnail)",
    fields: [
      { t: "clock", x: 2, y: 2, w: 30, h: 8, fs: 5 },
      { t: "elapsed", x: 68, y: 2, w: 30, h: 8, fs: 5, align: "right" },
      { t: "cur-thumb", x: 2, y: 12, w: 64, h: 70, label: "Sekarang" },
      { t: "next-thumb", x: 68, y: 12, w: 30, h: 40, label: "Berikutnya" },
      { t: "message", x: 2, y: 86, w: 96, h: 12, fs: 6 },
      { t: "countdown", x: 34, y: 2, w: 32, h: 8, fs: 5, align: "center" },
    ],
  },
  text: {
    name: "Teks Besar",
    fields: [
      { t: "clock", x: 2, y: 2, w: 30, h: 8, fs: 5 },
      { t: "elapsed", x: 68, y: 2, w: 30, h: 8, fs: 5, align: "right" },
      { t: "cur-text", x: 2, y: 12, w: 96, h: 46, fs: 9, label: "Sekarang" },
      { t: "next-text", x: 2, y: 60, w: 96, h: 24, fs: 5, label: "Berikutnya", dim: true },
      { t: "message", x: 2, y: 86, w: 96, h: 12, fs: 6 },
      { t: "countdown", x: 34, y: 2, w: 32, h: 8, fs: 5, align: "center" },
    ],
  },
  current: {
    name: "Hanya Sekarang",
    fields: [
      { t: "clock", x: 2, y: 2, w: 30, h: 8, fs: 5 },
      { t: "elapsed", x: 68, y: 2, w: 30, h: 8, fs: 5, align: "right" },
      { t: "cur-text", x: 2, y: 12, w: 96, h: 72, fs: 11 },
      { t: "message", x: 2, y: 86, w: 96, h: 12, fs: 6 },
      { t: "countdown", x: 34, y: 2, w: 32, h: 8, fs: 5, align: "center" },
    ],
  },
};

export const defaultLayout = () => ({
  preset: "text",
  scale: 1,
  clock: true,
  elapsed: true,
  message: true,
});

export function resolveLayout(l) {
  const cfg = { ...defaultLayout(), ...(l || {}) };
  const base = PRESETS[cfg.preset] || PRESETS.text;
  const fields = base.fields
    .filter((f) => cfg[f.t] !== false)
    .map((f) => ({ ...f, fs: f.fs ? f.fs * cfg.scale : undefined }));
  return { fields };
}