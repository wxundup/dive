// Dive is Pip, a small character at the top of the screen, and a bar that grows out from under it with whatever is needed.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { AnimatePresence, animate, motion, motionValue } from 'motion/react';
import { Pip, SIZE, TOP, EDGE, paint } from './pip.jsx';
import { COATS, MOODS } from './pip-draw.js';
import { Act, Icon, STEP, Words, useSize } from './bits.jsx';
import { Bars } from './bars.jsx';
import { Panel } from './panel.jsx';
import { Card } from './card.jsx';

const SPRING = { type: 'spring', stiffness: 400, damping: 30 };           // cult-ui dynamic-island
const TALL = { type: 'spring', stiffness: 550, damping: 45, mass: .7 };    // cult-ui morph-surface
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const TINT = { ask: '#ffd23f', bad: '#ff7d70', good: '#7fd6a0' };
const GAP = Math.round(TOP + SIZE * EDGE), REST = [30, 12];  // the bar at rest is hidden behind Pip's body
const HEAD = [6, 58], NEAR = 13;  // where the character is from top to bottom, and how far around it a click still counts: one more than LEAVE in app.py
MOODS.busy = { earL: .3, earR: .55, bendL: .6, bendR: .1, lookX: .4, lookY: -.85 };  // looks up at what it is working on in the background. It holds still, so it costs nothing
const LOOK = { coat: 'apricot', ears: 'paddle', wear: 'none' };
const start = { phase: 'starting', text: 'Starting', hint: '', running: false, steps: [], tasks: [], listening: true, problem: null, limits: null, cloud: false, claude: false, chatgpt: { on: false, busy: false, email: '', models: [] }, notes: {}, commands: [], keys: [], mics: [], overhear: false, teach: null, jobs: [], fast_problem: null, decider_problem: null, memory: { about: [], habits: [], recent: [] }, settings: { wake: [{ say: 'Hey Dive', heard: [] }], mode: 'wake', talk_key: 'right ctrl', idle_mark: true, look: LOOK, fast: false, background_model: 'opus', decider: 'free', memory: true } };

let bridge = null;
const call = (name, value = null) => bridge && bridge.call(name, JSON.stringify(value));
const level = { current: 0 };

function reduce(s, m) {
  if (m.type === 'state') {
    const fresh = (m.running && !s.running) || m.phase === 'idle';
    return { ...s, phase: m.phase, text: m.text, hint: m.hint, kind: m.kind || '', code: m.code || '', heard: m.heard || '', card: m.card || null, since: m.began ? m.began * 1000 : null, running: m.running, steps: fresh ? [] : s.steps, began: m.running ? (s.running ? s.began : Date.now()) : null };
  }
  if (m.type === 'step') return m.step.kind === 'say' ? s : { ...s, steps: [...s.steps, { ...m.step, id: Math.random() }] };
  if (m.type === 'history') return { ...s, tasks: m.tasks };
  if (m.type === 'settings') return { ...s, settings: { ...s.settings, ...m.settings }, keys: m.keys || s.keys, mics: m.mics || s.mics, cloud: !!m.cloud, claude: !!m.claude, chatgpt: m.chatgpt || s.chatgpt, notes: m.notes || {}, commands: m.commands || [], fast_problem: m.fast_problem || null, decider_problem: m.decider_problem || null, memory: { ...s.memory, ...m.memory } };
  if (m.type === 'jobs') return { ...s, jobs: m.jobs || [] };
  if (m.type === 'listening') return { ...s, listening: m.on, problem: m.problem };
  if (m.type === 'teach') return { ...s, teach: m.say ? m : null };
  if (m.type === 'ink') return { ...s, ink: m.on };
  if (m.type === 'overhear') return { ...s, overhear: m.on };
  if (m.type === 'limits') return { ...s, limits: m.windows };
  return s;
}

const middle = (width, height, top) => ({ position: 'absolute', left: `calc(50% - ${width / 2}px)`, top, width, height });

function Seconds({ since }) {
  const [, tick] = useState(0);
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 250); return () => clearInterval(t); }, []);
  const n = Math.floor((Date.now() - since) / 1000);
  return n >= 3 ? <span className="secs">{n} s</span> : null;
}

function View({ size, className = '', late = .03, children }) {
  const ref = useRef(null);
  useSize(ref, size);
  return <motion.div ref={ref} className={'fit ' + className} initial={calm ? false : { opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }}
    exit={{ opacity: 0, transition: { duration: calm ? 0 : .08 } }} transition={{ duration: calm ? 0 : .18, ease: [.2, 0, 0, 1], delay: calm ? 0 : late }}>{children}</motion.div>;
}

const mv = { w: motionValue(REST[0]), h: motionValue(REST[1]), fill: motionValue(0) };

function App() {
  const [s, set] = useState(start), [open, setOpen] = useState(false), [page, setPage] = useState('tasks'), [hover, setHover] = useState(false), [box, setBox] = useState(REST);
  const body = useRef(null), skin = useRef(null), pip = useRef(null), openRef = useRef(false);
  openRef.current = open;

  useEffect(() => {
    const on = (m) => {
      if (m.type === 'level') level.current = m.value;
      else if (m.type === 'hover') setHover(m.on);
      else if (m.type === 'open') { setPage('tasks'); setOpen(true); }
      else if (m.type === 'close') setOpen(false);
      else {
        if (m.type === 'state') { if (m.phase === 'done' || m.phase === 'working' && m.kind) pip.current?.nod(); if (m.phase === 'asking' || m.phase === 'working') setOpen(false); }
        set((p) => reduce(p, m));
      }
    };
    window.receive = on;
    if (window.qt) new QWebChannel(qt.webChannelTransport, (c) => { bridge = c.objects.bridge; bridge.event.connect((e) => on(JSON.parse(e))); call('ready', 'dive'); });
    const esc = (e) => { if (e.key === 'Escape' && openRef.current) setOpen(false); };
    window.addEventListener('keydown', esc); return () => window.removeEventListener('keydown', esc);
  }, []);
  const first = useRef(true);
  useEffect(() => { if (first.current) { first.current = false; return; } call('panel', open); }, [open]);

  const asleep = !s.listening && s.settings.mode !== 'key';
  const view = open ? 'panel' : s.phase === 'asking' ? 'ask' : s.phase === 'idle' ? (hover ? 'peek' : 'idle') : s.card && s.phase === 'say' ? 'card' : 'bar';
  const look = { ...LOOK, ...s.settings.look }, accent = (COATS[look.coat] || COATS.apricot)[4];
  const tint = view === 'ask' ? TINT.ask : s.phase === 'error' && !open ? TINT.bad : s.phase === 'done' && !open ? TINT.good : accent;
  const size = view === 'idle' ? REST : box;

  // one place writes the geometry, from springs that always start where the shape is now
  useLayoutEffect(() => {
    const put = () => {
      const w = Math.max(REST[0], mv.w.get()), h = Math.max(REST[1], mv.h.get());
      const at = { transform: `translate3d(${(innerWidth - w) / 2}px, ${GAP}px, 0)`, width: w + 'px', height: h + 'px' };
      Object.assign(body.current.style, at); Object.assign(skin.current.style, at);
      skin.current.style.opacity = body.current.style.opacity = Math.max(0, Math.min(1, mv.fill.get()));
    };
    put(); let asked = false; const soon = () => { if (!asked) { asked = true; queueMicrotask(() => { asked = false; put(); }); } };  // one write a frame
    const off = Object.values(mv).map((v) => v.on('change', soon)); addEventListener('resize', put);
    return () => { off.forEach((f) => f()); removeEventListener('resize', put); };
  }, []);
  const [w, h] = size;
  useEffect(() => {
    const go = (v, to, how) => calm ? v.set(to) : animate(v, to, how), idle = view === 'idle';
    go(mv.w, w, SPRING); go(mv.h, h, view === 'panel' || view === 'card' ? TALL : SPRING); go(mv.fill, idle ? 0 : 1, { duration: idle ? .08 : .06 });
  }, [w, h, view]);
  const wide = look.ears === 'floppy' ? 64 : 48, bar = view !== 'idle';
  useEffect(() => {  // what the mouse can touch: always the character, and the bar while there is one. app.py adds a little around both
    const tell = () => call('shape', [[(innerWidth - wide) / 2, HEAD[0], wide, HEAD[1]], ...(bar ? [[(innerWidth - w) / 2, GAP, w, h]] : [])]);
    tell(); addEventListener('resize', tell); return () => removeEventListener('resize', tell);
  }, [w, h, bar, wide, !!bridge]);

  useEffect(() => {  // the tray and the marks on the screen take on the same look
    const c = document.createElement('canvas'), shot = (mood) => { paint(c, 128 / (devicePixelRatio || 1), look, mood, true); return c.toDataURL(); };
    call('look', { accent, awake: shot('hear'), asleep: shot('sleep') });
  }, [look.coat, look.ears, look.wear, !!bridge]);

  const key = s.settings.talk_key.replace(/\b\w/g, (c) => c.toUpperCase());
  const hearing = s.phase === 'listening' || s.phase === 'starting', reading = s.phase === 'research', doing = reading || s.phase === 'working' && s.kind && s.kind !== 'you', thinking = s.phase === 'working' && !doing;
  const past = reading ? [] : (doing ? s.steps.slice(0, -1) : s.steps).filter((x) => x.kind !== 'you').slice(-5);
  const turned = useRef(-1e3), turn = (e) => { if (e.timeStamp - turned.current < 350) return; turned.current = e.timeStamp; open ? setOpen(false) : call('open'); };  // the second half of a double click does not undo the first
  const jobs = s.jobs.filter((j) => !['done', 'stopped', 'error'].includes(j.status)), job = jobs.find((j) => j.status === 'asking') || jobs[0], rest = asleep ? 'sleep' : jobs.length ? 'busy' : 'idle';
  const calls = open ? rest : { asking: 'ask', working: thinking ? 'think' : 'work', research: 'work', done: 'done', say: 'tell', error: 'sorry', stopped: 'idle', listening: 'hear' }[s.phase] || (hover && !asleep ? 'hear' : rest);
  const mood = s.overhear && calls === 'work' ? 'overwork' : s.overhear && !['hear', 'ask', 'think', 'sleep'].includes(calls) ? 'overhear' : calls;
  const quiet = view === 'idle' || view === 'peek';  // nothing in the bar takes a click but Clear drawing: the button behind it does, so there is one button
  return <div className="stage" style={{ '--tone': tint, '--accent': accent }} data-view={view} data-phase={open ? 'panel' : s.phase}>
    <Pip mood={mood} look={look} api={pip} level={level} calm={calm} held={view !== 'idle'} />
    <div ref={skin} className="skin" />
    {view !== 'ask' && <button className="headhit" aria-label={open ? 'Close Dive' : 'Open Dive'} onClick={turn} style={{ ...middle(...(view === 'peek' ? [w, h, GAP] : [wide, HEAD[1], HEAD[0]])), transform: 'none', borderRadius: 24 }}>
      {[[wide, HEAD[1], HEAD[0]], ...(view === 'peek' ? [[w, h, GAP]] : [])].map(([a, b, top], i) => <span key={i} style={{ ...middle(a + NEAR * 2, b + NEAR * 2, top - NEAR - (view === 'peek' ? GAP : HEAD[0])), borderRadius: 24 }} />)}</button>}
    <div ref={body} className="body" role="status" aria-live="polite" style={{ pointerEvents: quiet ? 'none' : 'auto' }}>
      <AnimatePresence initial={false}>
        {view === 'panel' && <View key="panel" late={.08} className="panel" size={setBox}><Panel s={s} call={call} close={() => setOpen(false)} page={page} setPage={setPage} /></View>}
        {view === 'ask' && <View key="ask" late={.06} size={setBox}><div className={'ask' + (s.code ? ' wide' : '')} role="alertdialog" aria-label={s.text}><div className="title">{s.text}</div>{s.code && <pre className="code" tabIndex={0} aria-label="The script">{s.code}</pre>}<small className={s.heard ? "heard" : ""}>{s.heard ? `“${s.heard}”` : s.hint}</small></div>
          <div className="row tight"><div className="acts"><button className="yes" onClick={() => call('answer', true)}>Allow</button><button onClick={() => call('answer', false)}>Cancel</button></div></div></View>}
        {view === 'card' && <View key="card" late={.06} size={setBox}><Card card={s.card} close={() => call('dismiss')} open={() => s.card.job ? call('open_job', s.card.job) : call('open_report', s.card.report)} /></View>}
        {view === 'peek' && <View key="peek" size={setBox}><div className="row">{jobs.length ? <div className="act"><span style={{ color: 'var(--soft)', whiteSpace: 'nowrap' }}>{job.status === 'asking' ? 'Needs your OK' : 'Working on'}</span><span className="what" style={jobs.length > 1 ? { maxWidth: 200 } : null}>{job.title}</span>{jobs.length > 1 && <span style={{ color: 'var(--soft)', whiteSpace: 'nowrap' }}>and {jobs.length - 1} more</span>}</div> : <div className="said one">{asleep ? 'Not listening' : s.settings.behind ? 'Background mode' : s.settings.mode === 'wake' ? `Say “${s.settings.wake[0].say}”` : s.settings.mode === 'key' ? `Hold ${key} and talk` : 'Listening'}</div>}{s.ink && <button className="wipe" style={{ pointerEvents: 'auto' }} onClick={() => call('wipe')}><Icon n="eraser-bold" />Clear drawing</button>}</div></View>}
        {view === 'bar' && <View key={doing ? 'do' : hearing || thinking ? 'words' : s.phase} size={setBox}><div className="row">
          {doing ? <div className="now"><AnimatePresence initial={false} mode="popLayout"><motion.div key={reading ? s.text : s.steps.length + s.text} className="act" initial={calm ? false : { y: 12, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: -12, opacity: 0, transition: { duration: calm ? 0 : .1 } }} transition={{ type: 'spring', duration: .26, bounce: 0 }}><Act kind={s.kind} text={s.text} /></motion.div></AnimatePresence></div>
            : <div className={'said' + (thinking ? ' think' : '')}><Words text={s.text || (hearing ? 'I’m listening' : '')} stagger={s.phase === 'say' ? 18 : 0} />{s.hint && !hearing && !thinking && <small>{s.hint}</small>}</div>}
          {(doing || thinking || (hearing && s.running)) && !!past.length && <div className="past" aria-hidden><AnimatePresence initial={false}>{past.map((x) => <motion.span key={x.id} initial={calm ? false : { scale: .5, opacity: 0 }} animate={{ scale: 1, opacity: 1 }} transition={{ type: 'spring', duration: .28, bounce: 0 }}><Icon n={STEP[x.kind] || 'check-bold'} /></motion.span>)}</AnimatePresence></div>}
          {hearing && <Bars level={level} calm={calm} />}
          {(doing || thinking) && (s.since || s.began) && <Seconds since={s.since || s.began} />}{reading && <button className="ib quit" aria-label="Stop the research" title="Stop the research" onClick={() => call('stop_research')}><Icon n="x-bold" /></button>}</div></View>}
      </AnimatePresence>
    </div>
  </div>;
}
createRoot(document.getElementById('root')).render(<App />);
