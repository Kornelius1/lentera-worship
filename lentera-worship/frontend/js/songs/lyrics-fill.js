import { splitLyrics, canonName } from "./songs.js";

const key = (s) =>
  String(s || "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "");

const split = (name) => {
  const m = /^(.*?)(\d*)$/.exec(key(canonName(name)));
  return { fam: m[1], num: m[2] ? Number(m[2]) : null };
};

export const parseLyrics = (raw) => splitLyrics(raw);

function chunksOf(sec) {
  const out = [[]];
  for (const l of sec.lines) {
    if (/^-{3,}$/.test(l)) out.push([]);
    else out[out.length - 1].push(l);
  }
  return out.filter((c) => c.length);
}

function withNumbers(sections) {
  const out = sections.map((s) => ({ ...s, ...split(s.name) }));
  const groups = new Map();
  for (const s of out) {
    if (!s.name) continue;
    if (!groups.has(s.fam)) groups.set(s.fam, []);
    groups.get(s.fam).push(s);
  }
  for (const list of groups.values()) {
    const bare = list.filter((s) => s.num == null);
    if (bare.length < 2) continue;
    const used = new Set(list.map((s) => s.num).filter((n) => n != null));
    let n = 1;
    for (const s of bare) {
      while (used.has(n)) n++;
      s.num = n;
      used.add(n);
    }
  }
  return out;
}

export function matchSlides(slides, sections) {
  const secs = withNumbers(sections);
  const byFam = new Map();
  for (const s of secs) {
    if (!s.name) continue;
    if (!byFam.has(s.fam)) byFam.set(s.fam, []);
    byFam.get(s.fam).push(s);
  }
  const seen = new Map();
  const results = slides.map((slide, index) => {
    const tagName =
      typeof slide.tag === "string" ? slide.tag : slide.tag?.name || "";
    const base = {
      index,
      itemId: slide.itemId,
      groupId: slide.groupId,
      label: slide.label || "",
      tag: tagName,
      section: null,
      text: null,
      warn: false,
      reason: "",
      sec: null,
    };
    if (!tagName) return { ...base, reason: "Slide has no tag" };
    const { fam, num } = split(tagName);
    const list = byFam.get(fam) || [];
    if (!list.length) {
      return { ...base, reason: "No matching section in the lyrics" };
    }
    let sec = null;
    if (num != null) {
      sec =
        list.find((s) => s.num === num) || (list.length === 1 ? list[0] : null);
      if (!sec) return { ...base, reason: "No section with this number" };
    } else if (list.length === 1) {
      sec = list[0];
    } else {
      const n = seen.get(fam) || 0;
      seen.set(fam, n + 1);
      sec = list[Math.min(n, list.length - 1)];
    }
    const text = chunksOf(sec)
      .map((c) => c.join("\n"))
      .join("\n");
    return { ...base, section: sec.name, text, sec };
  });

  const groups = new Map();
  for (const r of results) {
    if (!r.sec) continue;
    const k = `${secs.indexOf(r.sec)}|${r.tag}`;
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(r);
  }
  for (const list of groups.values()) {
    const chunks = chunksOf(list[0].sec);
    if (chunks.length < 2) continue;
    const mismatch = chunks.length !== list.length;
    list.forEach((r, i) => {
      r.text = chunks[i] ? chunks[i].join("\n") : null;
      if (!chunks[i]) r.reason = "No part left for this slide";
      if (mismatch) {
        r.warn = true;
        r.reason = `Section has ${chunks.length} parts but ${list.length} slides share this tag`;
      }
    });
  }
  return results.map(({ sec, ...r }) => r);
}

const natural = (a, b) =>
  String(a.label || "").localeCompare(String(b.label || ""), undefined, {
    numeric: true,
    sensitivity: "base",
  });

export function orderSlides(slides) {
  const out = [...slides];
  const byTag = new Map();
  slides.forEach((s, i) => {
    const t = typeof s.tag === "string" ? s.tag : s.tag?.name || "";
    if (!byTag.has(t)) byTag.set(t, []);
    byTag.get(t).push(i);
  });
  const fallback = [];
  for (const [tag, idxs] of byTag) {
    if (idxs.length < 2) continue;
    const labels = idxs.map((i) => String(slides[i].label || ""));
    const sortable =
      labels.every((l) => /\d/.test(l)) &&
      new Set(labels).size === labels.length;
    if (!sortable) {
      fallback.push(tag || "no tag");
      continue;
    }
    const sorted = idxs.map((i) => slides[i]).sort(natural);
    idxs.forEach((pos, k) => {
      out[pos] = sorted[k];
    });
  }
  return { slides: out, fallback };
}
