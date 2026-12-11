export const ed = {
  root: null, 
  items: [], 
  cur: 0, 
  sel: -1, 
  showBg: true,
  editing: null, 
  hist: [], 
  hi: 0, 
};

export const L = () => ed.items[ed.cur].layers;
export const q = (selector) => ed.root.querySelector(selector);
export const snapshot = () => JSON.stringify(ed.items.map((it) => it.layers));
export const isDirty = () => ed.items.some((it) => JSON.stringify(it.layers) !== it.orig);

const subs = new Map();
export function onEd(ev, fn) {
  if (!subs.has(ev)) subs.set(ev, []);
  subs.get(ev).push(fn);
}
export function fireEd(ev, arg) {
  for (const fn of subs.get(ev) || []) fn(arg);
}