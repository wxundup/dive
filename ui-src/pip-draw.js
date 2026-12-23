// Pip, the character: a round head, two big ears that show what it thinks it hears, and a small body it tucks away when the bar opens.
// Everything is drawn in a box of 100 by 100, with the ears free to stand out of it. A pose is plain numbers, so any two can be mixed.
export const COATS = {   // fur, its shade, muzzle and belly, inner ear, and the color the controls take from it
  apricot: ['#f3a268', '#d97f46', '#fff0de', '#a94a33', '#f7b27f'],
  oat: ['#f3e6d3', '#dcc6a8', '#fffaf2', '#e9a38f', '#ecd9bd'],
  butter: ['#f8cf5f', '#e3ab35', '#fff3cf', '#e98a5b', '#f8cf5f'],
  rose: ['#f5a7b4', '#df7f92', '#ffe6e6', '#c95b74', '#f7b0bc'],
  moss: ['#a5cc84', '#7eab5f', '#eef7dc', '#5f8c4a', '#b2d694'],
  sky: ['#86c5ee', '#579fd0', '#e6f5ff', '#3f7fb0', '#8fcbf2'],
  slate: ['#8d9aab', '#69778a', '#dfe5ec', '#4c586a', '#b3bfce'],
};
export const EARS = ['paddle', 'round', 'pointed', 'floppy'];
export const WEARS = ['none', 'headphones', 'beanie', 'bow'];
const INK = '#2a1f1c';

// ear: how far each one is raised (1 up, 0 at rest, -1 down). bend: the tip folding over. look: where the eyes go. lid: 1 open, 0 shut. glad: eyes as arcs.
export const REST = { earL: .1, earR: .35, bendL: 1, bendR: .15, lookX: 0, lookY: 0, lid: 1, glad: 0, tilt: 0, lift: 0, squash: 0, body: 1, gray: 0 };
export const MOODS = {
  idle: {},
  hear: { earL: 1, earR: 1, bendL: 0, bendR: 0, lookY: .1 },                       // both ears up: this is for me
  overhear: { earL: -.15, earR: .8, bendL: 1, bendR: 0, lookX: -.9, lookY: -.1 },  // one ear up, eyes elsewhere: someone is talking, not to me
  think: { earL: .55, earR: .75, bendL: .35, bendR: .1, lookX: .5, lookY: -.75, tilt: -3 },
  work: { earL: .35, earR: .5, bendL: .5, bendR: .1, lookX: .9, lookY: .25, lid: .86 },
  overwork: { earL: -.1, earR: .95, bendL: 1, bendR: 0, lookX: .9, lookY: .25, lid: .86 },
  ask: { earL: .95, earR: .55, bendL: 0, bendR: .55, tilt: 7 },
  done: { earL: .75, earR: .85, bendL: .1, bendR: 0, glad: 1 },
  tell: { earL: .6, earR: .7, bendL: .3, bendR: .1, lookX: .8 },
  sorry: { earL: -.75, earR: -.65, bendL: .5, bendR: .6, lookX: .3, lookY: .7, lid: .8, tilt: -3 },
  sleep: { earL: -.55, earR: -.4, bendL: .8, bendR: .7, lid: 0, gray: .55 },
};
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const mix = (a, b, k) => { a = hex(a); b = hex(b); return '#' + a.map((v, i) => Math.round(v + (b[i] - v) * k).toString(16).padStart(2, '0')).join(''); };
const dull = (c, k) => k ? mix(c, '#' + hex(c).reduce((s, v, i) => s + v * [.3, .59, .11][i], 0).toFixed(0).replace(/^/, '').split('.')[0].replace(/\d+/, (n) => (+n).toString(16).padStart(2, '0').repeat(3)), k) : c;

// kind: length, width at the root and at the tip, where it sits, and the angles at rest and raised
const SHAPE = { paddle: [36, 12, 25, 15, 42, .74, .24], round: [15, 25, 29, 21, 39, .66, .5], pointed: [30, 28, 5, 20, 42, .66, .3], floppy: [33, 15, 24, 25, 43, 2.35, 1.35] };
function ear(x, side, up, bend, kind, fur, shade, inner) {
  const [long, root, tip, dx, ry, rest, high] = SHAPE[kind] || SHAPE.paddle, rx = 50 + side * dx;
  const a0 = up > 0 ? rest + (high - rest) * up : rest - up * (kind === 'floppy' ? .45 : 1.1), fold = kind === 'round' ? 0 : bend * (kind === 'floppy' ? .25 : 1.9);
  const N = 16, pts = []; let px = rx, py = ry;
  for (let i = 0; i <= N; i++) { const t = i / N, a = a0 + fold * Math.max(0, Math.min(1, (t - .3) / .45)); if (i) { px += Math.sin(a) * side * long / N; py -= Math.cos(a) * long / N; } pts.push([px, py, a, (root + (tip - root) * (kind === 'pointed' ? t : Math.sin(Math.min(1, t * 1.25) * Math.PI / 2))) / 2]); }
  const run = (k, from, to, color) => {  // the outline of a shape that gets wider or narrower along the way
    const use = pts.slice(Math.round(from * N), Math.round(to * N) + 1), L = [], R = [];
    for (const [cx, cy, a, w] of use) { L.push([cx - Math.cos(a) * side * w * k, cy - Math.sin(a) * w * k]); R.push([cx + Math.cos(a) * side * w * k, cy + Math.sin(a) * w * k]); }
    x.fillStyle = x.strokeStyle = color; for (const [cx, cy, , w] of use) { x.beginPath(); x.arc(cx, cy, w * k * .97, 0, 7); x.fill(); }  // no gaps where it folds
    x.beginPath(); [...L, ...R.reverse()].forEach(([u, v], i) => i ? x.lineTo(u, v) : x.moveTo(u, v)); x.closePath(); x.fill();
    const e = use[use.length - 1]; x.beginPath(); x.arc(e[0], e[1], Math.max(e[3] * k, kind === 'pointed' ? 2.6 * k : 0), 0, 7); x.fill();
    if (from) { const b = use[0]; x.beginPath(); x.arc(b[0], b[1], b[3] * k, 0, 7); x.fill(); }
  };
  run(1, 0, 1, fur); run(kind === 'round' ? .52 : .5, kind === 'pointed' ? .18 : .32, kind === 'pointed' ? .74 : .94, bend > .6 && kind !== 'round' ? mix(inner, fur, .28) : inner);
}

function head(x) {  // wider at the cheeks than at the crown
  x.beginPath(); x.moveTo(50, 33); x.bezierCurveTo(70, 33, 84, 46, 84, 64); x.bezierCurveTo(84, 82, 69, 89, 50, 89); x.bezierCurveTo(31, 89, 16, 82, 16, 64); x.bezierCurveTo(16, 46, 30, 33, 50, 33); x.closePath();
}

// The paws on the edge of the bar. They are drawn in front of it, the rest behind it.
export function drawPaws(x, size, p, { coat = 'apricot' } = {}, edge = 83) {
  const [fur, shade] = (COATS[coat] || COATS.apricot).map((c) => dull(c, p.gray)), k = size / 100;
  x.save(); x.scale(k, k);
  for (const s of [-1, 1]) { x.fillStyle = shade; x.beginPath(); x.ellipse(50 + s * 27, edge + 9 - p.paws * 7.4, 8.6, 6.6, 0, 0, 7); x.globalAlpha = Math.min(1, p.paws * 1.4); x.fill(); x.fillStyle = fur; x.beginPath(); x.ellipse(50 + s * 27, edge + 8 - p.paws * 7.8, 8.2, 5.8, 0, 0, 7); x.fill(); }
  x.restore();
}

export function drawPip(x, size, p, { coat = 'apricot', ears = 'paddle', wear = 'none', flat = null } = {}) {
  let [fur, shade, belly, inner] = (COATS[coat] || COATS.apricot).map((c) => flat || dull(c, p.gray)); const ink = flat || INK, k = size / 100;
  x.save(); x.scale(k, k); x.translate(50, 92 - p.lift); x.rotate(p.tilt * Math.PI / 180); x.scale(1 + p.squash * .5, 1 - p.squash); x.translate(-50, -92);
  if (p.body > .02) {  // the body, tucked behind the head while the bar is open
    x.save(); x.translate(50, 84); x.scale(p.body, p.body); x.translate(-50, -84); x.fillStyle = shade; x.beginPath(); x.ellipse(50, 93, 21, 13, 0, 0, 7); x.fill();
    x.fillStyle = fur; for (const s of [-1, 1]) { x.beginPath(); x.ellipse(50 + s * 12, 103, 8.5, 5.5, 0, 0, 7); x.fill(); } x.restore();
  }
  ear(x, -1, p.earL, p.bendL, ears, fur, shade, inner); ear(x, 1, p.earR, p.bendR, ears, fur, shade, inner);
  if (wear === 'headphones') { x.strokeStyle = flat || '#38414f'; x.lineWidth = 6; x.lineCap = 'round'; x.beginPath(); x.arc(50, 62, 34.5, Math.PI * 1.06, Math.PI * 1.94); x.stroke(); }
  head(x); const g = x.createLinearGradient(0, 34, 0, 90); g.addColorStop(0, fur); g.addColorStop(.62, fur); g.addColorStop(1, shade); x.fillStyle = flat || g; x.fill();
  x.save(); head(x); x.clip();
  const lx = p.lookX * 4.2, ly = p.lookY * 3;
  x.fillStyle = belly; x.beginPath(); x.ellipse(50 + lx * .7, 80 + ly * .5, 17, 13, 0, 0, 7); x.fill(); x.restore();
  for (const s of [-1, 1]) {  // small eyes, far apart, low on the face
    const ex = 50 + s * 16.5 + lx, ey = 63 + ly; x.strokeStyle = x.fillStyle = ink; x.lineCap = 'round'; x.lineWidth = 3.6;
    if (p.glad > .5) { x.beginPath(); x.arc(ex, ey + 2.5, 4.6, Math.PI * 1.12, Math.PI * 1.88); x.stroke(); continue; }
    if (p.lid < .16) { x.beginPath(); x.arc(ex, ey - 2, 4.8, Math.PI * .16, Math.PI * .84); x.stroke(); continue; }
    x.beginPath(); x.ellipse(ex, ey, 4.5, 5.9 * p.lid, 0, 0, 7); x.fill();
    if (p.lid > .5 && !flat) { x.fillStyle = '#fff'; x.beginPath(); x.arc(ex + 1.5, ey - 2.2 * p.lid, 1.5, 0, 7); x.fill(); }
  }
  const nx = 50 + lx * 1.15, ny = 72.5 + ly; x.fillStyle = ink; x.beginPath(); x.ellipse(nx, ny, 3.4, 2.5, 0, 0, 7); x.fill();
  x.strokeStyle = ink; x.lineWidth = 2.2; x.beginPath(); x.moveTo(nx - 3.4, ny + 5.6); x.quadraticCurveTo(nx + .8, ny + 8.6, nx + 4.4, ny + 5); x.stroke();  // leans to one side, so it looks alive
  if (wear === 'headphones') for (const s of [-1, 1]) { x.fillStyle = flat || '#38414f'; x.beginPath(); x.roundRect(50 + s * 34 - 6.5, 54, 13, 22, 6); x.fill(); x.fillStyle = flat || '#ef7d5a'; x.beginPath(); x.roundRect(50 + s * 38 - 2.5, 58, 5, 14, 2.5); x.fill(); }
  if (wear === 'beanie') { x.fillStyle = flat || '#c8503a'; x.beginPath(); x.moveTo(24, 49); x.bezierCurveTo(24, 20, 76, 20, 76, 49); x.closePath(); x.fill(); x.fillStyle = flat || '#a33b29'; x.beginPath(); x.roundRect(20, 43, 60, 10, 5); x.fill(); }
  if (wear === 'bow') { x.fillStyle = flat || '#d9583f'; for (const s of [-1, 1]) { x.beginPath(); x.moveTo(50, 93); x.quadraticCurveTo(50 + s * 9, 84, 50 + s * 15, 87); x.quadraticCurveTo(50 + s * 18, 93, 50 + s * 15, 99); x.quadraticCurveTo(50 + s * 9, 102, 50, 93); x.fill(); } x.fillStyle = flat || '#a83c28'; x.beginPath(); x.arc(50, 93, 3.6, 0, 7); x.fill(); }
  x.restore();
}
