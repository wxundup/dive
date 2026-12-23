// An answer with a picture: a chart, a table, steps or a diagram, in Dive's own bar. The numbers come from the model, checked in sketch.py.
import { useState } from 'react';
import { Icon } from './bits.jsx';

const say = (v, unit) => {
  const n = v.toLocaleString(undefined, { maximumFractionDigits: Math.abs(v) < 10 ? 2 : 1 });
  return !unit ? n : /^[$€£¥]$/.test(unit) ? (v < 0 ? '-' : '') + unit + n.replace('-', '') : n + (/^[%°]/.test(unit) ? '' : ' ') + unit;
};

function BarsView({ items, unit }) {
  const top = Math.max(0, ...items.map((i) => i[1])), low = Math.min(0, ...items.map((i) => i[1])), all = top - low || 1, zero = -low / all;
  return <div className="c-bars" role="img" aria-label={items.map(([n, v]) => `${n} ${say(v, unit)}`).join(', ')}>
    {items.map(([n, v], i) => <div key={i} title={`${n}: ${say(v, unit)}`}><span>{n}</span>
      <i><b style={{ left: (v < 0 ? zero + v / all : zero) * 100 + '%', width: Math.max(.8, Math.abs(v) / all * 100) + '%', borderRadius: v < 0 ? '4px 0 0 4px' : '0 4px 4px 0', transformOrigin: v < 0 ? '100% 50%' : '0 50%', animationDelay: i * 35 + 'ms' }} /></i><em>{say(v, unit)}</em></div>)}
  </div>;
}

function LineView({ items, unit, W }) {
  const [at, setAt] = useState(null), H = W > 400 ? 200 : 116, pad = 8, vals = items.map((i) => i[1]);
  let lo = Math.min(...vals), hi = Math.max(...vals); if (lo > 0 && lo < hi * .5) lo = 0; if (hi === lo) { hi += 1; lo -= 1; }
  const x = (i) => pad + i / (items.length - 1) * (W - pad * 2), y = (v) => 22 + (1 - (v - lo) / (hi - lo)) * (H - 32), pick = at ?? items.length - 1;
  const move = (e) => { const r = e.currentTarget.getBoundingClientRect(); setAt(Math.max(0, Math.min(items.length - 1, Math.round(((e.clientX - r.left) / r.width * W - pad) / (W - pad * 2) * (items.length - 1))))); };
  const edge = x(pick) < 50 ? 'start' : x(pick) > W - 50 ? 'end' : 'middle';
  return <div className="c-line"><svg style={{ width: '100%', maxWidth: W }} viewBox={`0 0 ${W} ${H}`} onPointerMove={move} onPointerLeave={() => setAt(null)} role="img" aria-label={items.map(([n, v]) => `${n} ${say(v, unit)}`).join(', ')}>
    {[lo, hi].map((v) => <line key={v} x1={pad} x2={W - pad} y1={y(v)} y2={y(v)} className="grid" />)}
    {at !== null && <line x1={x(pick)} x2={x(pick)} y1={20} y2={H - 8} className="cross" />}
    <polyline points={vals.map((v, i) => `${x(i)},${y(v)}`).join(' ')} pathLength="1" className="run" />
    <circle cx={x(pick)} cy={y(vals[pick])} r="4.5" className="dot" />
    {at !== null && <text x={Math.max(pad, Math.min(W - pad, x(pick)))} y={12} textAnchor={edge}>{say(vals[pick], unit)}</text>}</svg>
    <div className="ends">{(at !== null ? [pick] : [0, items.length - 1]).map((i) => <span key={i}>{items[i][0]}{at === null && <b>{say(vals[i], unit)}</b>}</span>)}</div></div>;
}

const numeric = (c) => /^[-+$€£¥]?[\d.,]+\s?\S{0,4}$/.test(c);
function TableView({ columns, rows }) {
  const right = (n) => n > 0 && rows.every((r) => !r[n] || numeric(r[n])) ? 'r' : undefined;
  return <table>{!!columns.length && <thead><tr>{columns.map((c, n) => <th key={n} className={right(n)}>{c}</th>)}</tr></thead>}
    <tbody>{rows.map((r, i) => <tr key={i}>{r.map((c, n) => <td key={n} className={right(n)}>{c}</td>)}</tr>)}</tbody></table>;
}

function FlowView({ w, h, items, W, H }) {
  const wide = Math.min(w * (W > 400 ? 1.15 : 1), W, w * H / h), mid = (b) => [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
  return <svg className="c-flow" style={{ width: '100%', maxWidth: wide }} viewBox={`0 0 ${w} ${h}`} role="img" aria-label={items.filter((o) => o.text).map((o) => o.text).join(', ')}>
    <defs><marker id="tip" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path d="M1 1 8 5 1 9" /></marker></defs>
    {items.filter((o) => o.points).map((o, i) => { const p = o.points, a = p[o.seg], b = p[o.seg + 1], c = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], t = o.text || '';
      return <g key={i}><polyline points={p.map((q) => q.join()).join(' ')} markerEnd="url(#tip)" />{t && <><rect className="gap" x={c[0] - t.length * 3.6 - 4} y={c[1] - 10} width={t.length * 7.2 + 8} height={20} /><text className="on" x={c[0]} y={c[1]}>{t}</text></>}</g>; })}
    {items.filter((o) => o.box).map((o, i) => { const [l, t, r, b] = o.box, [x, y] = mid(o.box), rows = (o.text || '').split('\n');
      return <g key={'b' + i}>{o.t === 'diamond' ? <polygon points={`${x},${t} ${r},${y} ${x},${b} ${l},${y}`} /> : o.t === 'ellipse' ? <ellipse cx={x} cy={y} rx={(r - l) / 2} ry={(b - t) / 2} /> : <rect x={l} y={t} width={r - l} height={b - t} rx="10" />}
        {rows.map((s, n) => <text key={n} x={x} y={y + (n - (rows.length - 1) / 2) * 20}>{s}</text>)}</g>; })}</svg>;
}

export const Picture = ({ v, W = 316, FW = 408, FH = 372 }) => <div className="view">{v.kind === 'bars' ? <BarsView {...v} /> : v.kind === 'line' ? <LineView {...v} W={W} /> : v.kind === 'table' ? <TableView {...v} /> : v.kind === 'flow' ? <FlowView {...v} W={FW} H={FH} /> : <ol>{v.items.map((s, i) => <li key={i}>{s}</li>)}</ol>}</div>;

export function Card({ card, close, open }) {
  const v = card.view;
  return <div className={'card' + (v && v.kind === 'flow' ? ' open' : '')}>
    <div className="top"><div className="title">{card.title || card.text}</div><button className="ib" aria-label="Close" onClick={close}><Icon n="x-bold" /></button></div>
    {v && <Picture v={v} FH={card.report ? 232 : 372} />}
    {card.title && card.text && <p className={card.report ? 'brief' : ''}>{card.text}</p>}
    {card.job && <button className="cta" onClick={open}><Icon n="arrow-square-out-bold" />{card.files > 1 ? 'Open the folder' : 'Open the file'}</button>}
    {card.report && <button className="cta" onClick={open}><Icon n="arrow-square-out-bold" />Open the report</button>}</div>;
}
