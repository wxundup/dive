// The banner and the row of moods in the README, drawn with the code that draws Pip in the app.
import { drawPip, MOODS, REST } from '../../ui-src/pip-draw.js';
const pose = (m) => ({ ...REST, ...MOODS[m] }), ease = (k) => k < .5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2;
const mix = (a, b, k) => Object.fromEntries(Object.keys(a).map((n) => [n, a[n] + (b[n] - a[n]) * k]));
function put(c, size, p, look) {  // room above and beside, because ears stand out of the box they are drawn in
  const r = 3; c.width = size * 1.6 * r; c.height = size * 1.5 * r; c.style.width = size * 1.6 + 'px'; c.style.height = size * 1.5 + 'px';
  const x = c.getContext('2d'); x.setTransform(r, 0, 0, r, size * .3 * r, size * .36 * r); drawPip(x, size, p, look);
}
// seconds, mood: it listens, turns away for talk that is not for it, listens again, is glad
const STORY = [[0, 'idle'], [1.1, 'hear'], [2.5, 'overhear'], [3.9, 'think'], [4.9, 'done'], [6.2, 'idle']], LONG = 7;
window.banner = (t) => {
  let i = STORY.length - 1; while (STORY[i][0] > t) i--;
  const from = pose(i ? STORY[i - 1][1] : 'idle'), to = pose(STORY[i][1]), k = Math.min(1, (t - STORY[i][0]) / .28), p = mix(from, to, ease(k));
  if (i) { const s = Math.sin(Math.min(1, (t - STORY[i][0]) / .34) * Math.PI); p.lift = (p.lift || 0) + s * (STORY[i][1] === 'done' ? 9 : 2.5); p.squash = -.05 * s; }
  p.glad = k > .5 ? to.glad : from.glad; for (const b of [.6, 3.3, 6.7]) { const d = Math.abs(t - b); if (d < .09) p.lid = Math.min(p.lid, d / .09); }
  put(document.querySelector('#pip'), 132, p, {});
};
const ROW = [['hear', {}], ['overhear', { coat: 'moss' }], ['think', { coat: 'sky', ears: 'pointed' }], ['ask', { coat: 'butter', ears: 'round', wear: 'headphones' }], ['done', { coat: 'rose', ears: 'floppy', wear: 'bow' }], ['sleep', { coat: 'oat', wear: 'beanie' }]];
window.moods = () => document.querySelectorAll('.mood canvas').forEach((c, i) => put(c, 104, pose(ROW[i][0]), ROW[i][1]));
document.querySelector('#pip') ? window.banner(0) : window.moods();
