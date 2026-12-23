// Four bars that follow the voice, so it is plain that Dive hears.
import { useEffect, useRef } from 'react';
export function Bars({ level, calm }) {
  const ref = useRef(null);
  useEffect(() => {
    if (calm) return;
    const el = [...ref.current.children], v = [0, 0, 0, 0]; let frame, last = 0;
    const go = (now) => {
      frame = requestAnimationFrame(go); if (now - last < 11) return; const dt = Math.min(.05, (now - last) / 1000); last = now;
      el.forEach((e, i) => { const to = level.current * (.62 + .38 * Math.sin(now / (92 + i * 23) + i * 1.9)); v[i] += (to - v[i]) * (1 - Math.exp(-dt * (to > v[i] ? 24 : 9))); e.style.transform = `scaleY(${.2 + .8 * v[i]})`; });
    };
    frame = requestAnimationFrame(go); return () => cancelAnimationFrame(frame);
  }, []);
  return <span ref={ref} className="bars" aria-hidden><i /><i /><i /><i /></span>;
}
