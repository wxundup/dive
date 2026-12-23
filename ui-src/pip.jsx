// Pip on screen. It stays in one place, peeks over the bar when that opens, and only draws while something about it changes.
import { useEffect, useRef } from 'react';
import { drawPip, drawPaws, REST, MOODS } from './pip-draw.js';

export const SIZE = 48, TOP = 11, EDGE = .83;  // EDGE: how much of it shows above the bar
const PAD = 22, KEYS = Object.keys(REST), EAR = new Set(['earL', 'earR', 'bendL', 'bendR']);

export function Pip({ mood, look, api, level, calm, held }) {
  const back = useRef(null), front = useRef(null), want = useRef({});
  want.current = { mood, look, calm, held };
  useEffect(() => {
    const dpr = Math.min(3, devicePixelRatio || 1), px = SIZE + PAD * 2, [a, b] = [back.current, front.current].map((c) => { c.width = c.height = Math.round(px * dpr); return c.getContext('2d'); });
    const p = { ...REST, paws: 0 }, v = {}; let frame = 0, timer = 0, last = 0, voice = 0, shut = 0, nod = 0, flick = 0, blinkAt = performance.now() + 2500, flickAt = blinkAt + 9000, was = '';
    const clear = (x) => { x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, px * dpr, px * dpr); x.setTransform(dpr, 0, 0, dpr, PAD * dpr, PAD * dpr); };
    const draw = () => { clear(a); drawPip(a, SIZE, p, want.current.look); clear(b); if (p.paws > .02) drawPaws(b, SIZE, p, want.current.look, EDGE * 100); };
    const wake = () => { if (!frame) { clearTimeout(timer); last = performance.now(); frame = requestAnimationFrame(tick); } };
    api.current = { nod: () => { nod = performance.now(); wake(); } };
    api.wake = wake;
    function tick(now) {
      frame = requestAnimationFrame(tick);
      if (now - last < 11) return;  // 60 a second is all the window shows
      const w = want.current, dt = Math.min(.032, (now - last) / 1000), to = { ...REST, ...MOODS[w.mood], paws: w.held ? 1 : 0 }; last = now;
      if (w.calm) { Object.assign(p, to); draw(); cancelAnimationFrame(frame); frame = 0; return; }
      const loud = w.mood === 'hear' ? level.current : 0; voice += (loud - voice) * (1 - Math.exp(-dt * (loud > voice ? 20 : 7)));
      if (w.mood === 'hear') { to.earL = .72 + voice * .45; to.earR = .82 + voice * .4; to.bendL = .16 * (1 - voice); to.lift = voice * 1.6; }
      if (w.mood === 'think') { to.earL += Math.sin(now / 260) * .13; to.earR += Math.sin(now / 260 + 1.4) * .1; }
      if (now > blinkAt && w.mood !== 'sleep') { shut = now; blinkAt = now + 3500 + Math.random() * 4500; }
      if (now > flickAt && w.mood === 'idle') { flick = now; flickAt = now + 16000 + Math.random() * 16000; }
      if (now - shut < 110 && !to.glad) to.lid = 0;
      if (now - flick < 130) to.earR += .4;
      if (now - nod < 120) to.lift = -2.2;
      p.glad = to.glad; let still = true;
      for (const k of KEYS.concat('paws')) {
        if (k === 'glad') continue;
        const stiff = k === 'lid' ? 2400 : EAR.has(k) ? 300 : 340, damp = k === 'lid' ? 95 : EAR.has(k) ? 25 : 35;  // the ears swing a little past, the rest does not
        for (let i = 0; i < 2; i++) { v[k] = (v[k] || 0) + (stiff * (to[k] - p[k]) - damp * (v[k] || 0)) * dt / 2; p[k] += v[k] * dt / 2; }
        if (Math.abs(to[k] - p[k]) < .004 && Math.abs(v[k]) < .02) { p[k] = to[k]; v[k] = 0; } else still = false;
      }
      p.lid = Math.max(0, Math.min(1, p.lid)); draw();
      const key = w.mood + JSON.stringify(w.look) + w.held;
      if (still && was === key && w.mood !== 'hear' && w.mood !== 'think' && now - shut > 200 && now - flick > 200 && now - nod > 200) {
        cancelAnimationFrame(frame); frame = 0;
        if (w.mood !== 'sleep') timer = setTimeout(wake, Math.max(60, Math.min(blinkAt, w.mood === 'idle' ? flickAt : Infinity) - now));
      }
      was = key;
    }
    draw(); wake();
    return () => { cancelAnimationFrame(frame); clearTimeout(timer); };
  }, []);
  useEffect(() => { api.wake?.(); }, [mood, held, calm, look.coat, look.ears, look.wear]);
  const at = { position: 'absolute', left: `calc(50% - ${SIZE / 2 + PAD}px)`, top: TOP - PAD, width: SIZE + PAD * 2, height: SIZE + PAD * 2, pointerEvents: 'none' };
  return [<canvas key="pip" ref={back} className="pip" aria-hidden style={at} />, <canvas key="paws" ref={front} className="paws" aria-hidden style={at} />];
}

// A still one, for the choices in the settings and for the tray.
export function paint(canvas, size, look, mood = 'hear', whole = false) {
  const k = devicePixelRatio || 1; canvas.width = canvas.height = Math.round(size * k); const x = canvas.getContext('2d'), s = size * (whole ? .8 : .74);
  x.setTransform(k, 0, 0, k, (size - s) / 2 * k, (size - s) * (whole ? .62 : .9) * k); drawPip(x, s, { ...REST, ...MOODS[mood], body: whole ? 1 : 0 }, look);
}
export function Still({ size = 36, look, mood }) {
  const ref = useRef(null);
  useEffect(() => paint(ref.current, size, look, mood), [size, look.coat, look.ears, look.wear, mood]);
  return <canvas ref={ref} aria-hidden style={{ width: size, height: size, display: 'block' }} />;
}
