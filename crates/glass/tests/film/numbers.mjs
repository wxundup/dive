// Takes the numbers out of docs/look/dive-loop.html by running its own code: node crates/glass/tests/film/numbers.mjs
import { readFileSync, writeFileSync } from 'node:fs';
const here = new URL('.', import.meta.url), page = readFileSync(new URL('../../../../docs/look/dive-loop.html', here), 'utf8');
let code = page.slice(page.lastIndexOf('<script>') + 8, page.lastIndexOf('</script>')).trim().replace(/^\{/, '').replace(/\}$/, '');
code = code.slice(0, code.indexOf('// ---- playing it'));
// a ruler without a browser: every letter as wide as this, times the size
const wide = (c) => 'il.,:?’'.includes(c) ? .27 : 'mMWw'.includes(c) ? .85 : c === ' ' ? .25 : /[A-Z0-9€]/.test(c) ? .62 : .54;
const ruler = { font: '', measureText(s) { const px = parseFloat(this.font.split(' ')[1]); return { width: [...s].reduce((n, c) => n + wide(c) * px, 0) }; } };
globalThis.document = { createElement: () => ({ getContext: () => ruler }) };
const film = new Function(code + '; build(); return { voice, shape, one, porto, ask, last, FONT, wide, span, sine, out };')();
const round = (x) => Math.round(x * 1e4) / 1e4, times = [];
for (let t = 0; t < 46; t += .37) times.push(round(t));
times.push(6.7, 6.9, 7.6, 9.3, 9.9, 11.2, 11.7, 13.7, 15.4, 15.7, 16.7, 17.45, 17.7, 18.8, 19.3, 21.9, 22.7, 23.0, 23.6, 25.9, 26.5, 27.0, 28.3, 28.5, 31.2, 32.0, 32.7, 34.4, 35.5, 36.9, 40.3, 44.4);
const shapes = times.map((t) => { const m = film.shape(t); return { t, voice: film.voice(t), w: round(m.w), fill: round(m.fill), c: m.c.map(round), a: m.a.map(round), s: m.S.map((q) => q.filter((_, j) => j % 9 === 0).flat().map(round)) }; });
const text = (s, name, words, px, end) => {
  const L = [...words].map((_, i) => [film.wide(words.slice(0, i), film.FONT(px)), film.wide(words.slice(0, i + 1), film.FONT(px))].map(round));
  const seen = [];
  for (let k = 0; k <= 1.4; k += .1) { const t = s.a + s.d * k, p = s.at(t), alpha = []; let all = 1; const x = { save() { this.k = 1; }, restore() {}, translate(_, y) { this.y = y; }, beginPath() {}, rect() {}, clip() {}, set globalAlpha(v) { this.v = v; }, get globalAlpha() { return 1; }, fillText() { alpha.push([round(this.v), round(this.y)]); } }; s.paint(x, t, '#fff'); seen.push({ t: round(t), at: [round(p.x), round(p.y)], letters: alpha }); }
  return { name, words, px, end, x0: s.x0, y: s.y, a: s.a, d: s.d, r: s.r, w: s.W, letters: L, seen };
};
const texts = [text(film.one, 'one', 'Sunny until Friday', 96, 'stop'), text(film.porto, 'porto', 'Porto', 26, 'none'), text(film.ask, 'ask', 'Buy it for €24.50?', 44, 'ask'), text(film.last, 'last', 'You leave Thursday at 09:10', 80, 'stop')];
writeFileSync(new URL('numbers.json', here), JSON.stringify({ shapes, texts }));
console.log(shapes.length, 'moments,', texts.length, 'texts');
