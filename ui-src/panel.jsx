import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Icon, STEP } from './bits.jsx';
import { Still, SIZE, TOP, EDGE } from './pip.jsx';
import { COATS, EARS, WEARS } from './pip-draw.js';

const title = (k) => k.replace(/\b\w/g, (c) => c.toUpperCase());
const clock = (s) => new Date(s * 1000).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
const modes = (say) => ({ wake: `After “${say}”`, open: 'To any command', key: 'Only while I hold a key' });
// Seconds until the answer starts, and what 1,000 replies cost on OpenRouter. Claude: bench/claude_speed.py, the rest: tests/coherence.py and tests/brains.py, December 2026.
const PLAN = 'Your plan';
const CLAUDE = [['haiku', 'Claude Haiku 5.5', '', '0.6 s', PLAN], ['sonnet', 'Claude Sonnet 5.6', '', '0.6 s', PLAN], ['opus', 'Claude Opus 5.6', '', '0.6 s', PLAN], ['auto', 'Claude, picked per task', '', '', PLAN]];
const PAID = [['glm', 'GLM 5.3 + Luna', '', '0.5 s', '$0.31'], ['luna', 'GPT-6 Luna', '', '0.8 s', '$0.08'], ['deepseek', 'DeepSeek 4.1 Flash', 'more mistakes', '0.5 s', '$0.16'], ['qwen', 'Qwen4', '', '0.9 s', '$0.18']];
const BEHIND = [['opus', 'Claude Opus 5.6'], ['sonnet', 'Claude Sonnet 5.6'], ['auto', 'Picked per task']];
const DECIDERS = [['free', 'Free model', 'Perplexity Decider', '', 'Free'], ['jev', 'Paid model', 'Jev', '', 'About $0.01 per 1,000'], ['off', 'Off']];
const Fold = ({ on, children }) => <div className="more"><div inert={!on}>{children}</div></div>;

function Task({ t, on, toggle, again, open }) {
  const ok = t.status === 'done';
  return <div className={'item task' + (on ? ' on' : '')}>
    <button aria-expanded={on} onClick={toggle}><Icon n={ok ? 'check-bold' : t.status === 'error' ? 'warning-bold' : 'hand-palm-fill'} /><span>{t.command}</span><em>{t.secs.toFixed(1)} s</em></button>
    <Fold on={on}><div className="detail">
      {(t.result !== 'Done') && <p>{t.result}</p>}
      {!!t.steps.length && <ol>{t.steps.map((s, i) => <li key={i}><Icon n={STEP[s.kind] || 'check-bold'} /><span>{s.text}</span><b>{s.t}</b></li>)}</ol>}
      <div className="both">{(t.report || !!t.files?.length) && <button className="again" onClick={open}><Icon n="arrow-square-out-bold" />{t.report ? 'Open the report' : t.files.length > 1 ? 'Open the folder' : 'Open the file'}</button>}
        <button className="again" onClick={again}><Icon n="arrow-clockwise-bold" />Run again</button></div>
    </div></Fold>
  </div>;
}
function Row({ n, children, ...p }) {
  return <button className="pick act" {...p}><span>{children}</span><Icon n={n} /></button>;
}
function ChatGPT({ s, call, on, toggle }) {
  const c = s.chatgpt, note = s.notes.chatgpt;
  return <div className={'item gap' + (on ? ' on' : '')}>
    <button aria-expanded={on} onClick={toggle}><span>ChatGPT</span><em>{c.busy ? 'Waiting for the browser' : c.on ? 'Signed in' : 'Not signed in'}</em><Icon n="caret-down-bold" className="car" /></button>
    <Fold on={on}><div className="picks">
      {note && <p className="note" role="alert">{note}</p>}
      {c.on ? <><p className="note soft">{c.email}</p>
        <Row n="arrow-square-out-bold" onClick={() => call('browse', 'usage')}>Manage usage</Row>
        <Row n="sign-out-bold" onClick={() => call('sign_out')}>Sign out</Row></>
        : c.busy ? <button className="cta" onClick={() => call('cancel_sign_in')}>Cancel</button>
          : <><p className="note soft">Uses the plan you already have. No API key needed.</p>
            <button className="cta" onClick={() => call('sign_in')}><Icon n="open-ai-logo-bold" />Continue with ChatGPT</button></>}
    </div></Fold></div>;
}
function Wake({ s, call, on, toggle }) {  // what they say to call Dive
  const [line, setLine] = useState(''), all = s.settings.wake, note = s.notes.wake, t = s.teach, before = useRef(all.length);
  useEffect(() => { if (all.length > before.current) setLine(''); before.current = all.length; }, [all.length]);
  useEffect(() => () => call('end_teaching'), []);
  return <div className={'item' + (on ? ' on' : '')}>
    <button aria-expanded={on} onClick={toggle}><span>Wake phrase</span><em>{all.map((p) => p.say).join(', ')}</em><Icon n="caret-down-bold" className="car" /></button>
    <Fold on={on}><div className="picks">
      {all.map((p) => <div className="own" key={p.say}>
        <div className="pick"><span>{p.say}{t && t.say === p.say ? <small role="status">{t.heard.length ? `Heard “${t.heard[t.heard.length - 1]}”. ` : ''}Say it {t.of - t.heard.length === 1 ? 'once more' : `${t.of - t.heard.length}${t.heard.length ? ' more' : ''} times`}</small> : !!p.heard.length && <small>Also hears “{p.heard.slice(0, 3).join('”, “')}”</small>}</span></div>
        <button className={'ib' + (t && t.say === p.say ? ' on' : '')} aria-label={`Teach Dive how you say ${p.say}`} title="Teach Dive how you say it" onClick={() => t && t.say === p.say ? call('end_teaching') : call('teach', p.say)}><Icon n="microphone-fill" /></button>
        {all.length > 1 && <button className="ib" aria-label={`Remove ${p.say}`} title="Remove" onClick={() => call('drop_wake', p.say)}><Icon n="trash-bold" /></button>}</div>)}
      <form className="box key phrase" onSubmit={(e) => { e.preventDefault(); if (line.trim()) call('new_wake', line.trim()); }}>
        <input value={line} onChange={(e) => setLine(e.target.value)} placeholder="Add one, like Hey Jarvis" aria-label="New wake phrase" maxLength={60} spellCheck={false} />
        {line.trim() && <button className="ib send" aria-label="Add the phrase" title="Add"><Icon n="check-bold" /></button>}</form>
      {note && <p className="note" role="alert">{note}</p>}
    </div></Fold></div>;
}
function OpenRouter({ s, call, on, toggle }) {
  const [key, setKey] = useState(''), [busy, setBusy] = useState(false), note = s.notes.openrouter;
  useEffect(() => { setBusy(false); if (s.cloud && !note) setKey(''); }, [s.cloud, s.notes]);
  return <div className={'item' + (on ? ' on' : '')}>
    <button aria-expanded={on} onClick={toggle}><span>OpenRouter</span><em>{s.cloud ? 'Key saved' : 'No key'}</em><Icon n="caret-down-bold" className="car" /></button>
    <Fold on={on}><div className="picks">
      <form className="box key" onSubmit={(e) => { e.preventDefault(); if (key.trim() && !busy) { setBusy(true); call('save_key', key.trim()); } }}>
        <input type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} placeholder={s.cloud ? 'Replace the key' : 'Paste your API key'} aria-label="OpenRouter API key" maxLength={300} spellCheck={false} />
        {key.trim() && <button className="ib send" disabled={busy} aria-label="Save the key" title="Save"><Icon n={busy ? 'arrow-clockwise-bold' : 'check-bold'} /></button>}</form>
      {note && <p className="note" role="alert">{note}</p>}
      <Row n="arrow-square-out-bold" onClick={() => call('browse', 'key')}>Get a key</Row>
      {s.cloud && <Row n="trash-bold" onClick={() => call('remove_key')}>Remove the key</Row>}
    </div></Fold></div>;
}
const Under = ({ children }) => children ? <p className="under" role="status">{children}</p> : null;  // why a choice does not do what it says
function Choice({ name, value, options, on, toggle, pick, gap, under, note }) {
  return <div className={'item' + (on ? ' on' : '') + (gap ? ' gap' : '')}>
    <button aria-expanded={on} onClick={toggle}><span>{name}</span><em>{options.find((o) => o[0] === value)?.[1] ?? value}</em><Icon n="caret-down-bold" className="car" /></button>
    <Under>{under}</Under>
    <Fold on={on}><div className="picks"><div role="radiogroup" aria-label={name}>{options.map(([v, label, but, start, price]) =>
      <button key={v} className="pick" role="radio" aria-checked={v === value} onClick={() => { pick(v); toggle(); }}><span>{label}{but && <small className="but">{but}</small>}</span>{start && <i>{start}</i>}{price && <i className="price">{price}</i>}<Icon n="check-bold" /></button>)}</div>
      {note && <p className="note soft">{note}</p>}</div></Fold>
  </div>;
}
const Switch = ({ name, on, flip, under }) => <div className="item"><button role="switch" aria-checked={!!on} onClick={flip}><span>{name}</span><b className="sw" /></button><Under>{under}</Under></div>;
function Twice({ children, again, go, className }) {  // cannot be undone, so it takes a second click
  const [sure, setSure] = useState(false);
  useEffect(() => { if (sure) { const t = setTimeout(() => setSure(false), 3000); return () => clearTimeout(t); } }, [sure]);
  return <button className={className} onClick={() => { if (sure) go(); setSure(!sure); }}><span>{sure ? again : children}</span><Icon n="trash-bold" /></button>;
}
const KINDS = [['about', 'About you'], ['habits', 'Habits'], ['recent', 'Recent']];
function Memory({ s, call, on, toggle }) {  // one kind at a time, so that a full memory still fits on the screen
  const all = s.memory || {}, keeps = !!s.settings.memory, there = KINDS.filter(([k]) => all[k]?.length), [kind, setKind] = useState('about');
  const now = there.some(([k]) => k === kind) ? kind : there[0]?.[0], facts = (all.about?.length || 0) + (all.habits?.length || 0);
  return <div className={'item' + (on ? ' on' : '')}>
    <button aria-expanded={on} onClick={toggle}><span>Memory</span><em>{!keeps ? 'Off' : facts ? `${facts} fact${facts === 1 ? '' : 's'}` : 'On'}</em><Icon n="caret-down-bold" className="car" /></button>
    <Fold on={on}><div className="picks">
      <button className="pick" role="switch" aria-checked={keeps} onClick={() => call('set', { memory: !keeps })}><span>Remember things about me</span><b className="sw" /></button>
      {there.length > 1 && <div className="kinds">{there.map(([k, name]) => <button key={k} aria-pressed={k === now} onClick={() => setKind(k)}>{name}</button>)}</div>}
      {now ? <ul className="facts" aria-label={KINDS.find(([k]) => k === now)[1]}>{all[now].map((f, i) => <li key={i + f}><span>{f}</span><button className="ib" aria-label={`Forget: ${f}`} title="Forget" onClick={() => call('forget_fact', f)}><Icon n="x-bold" /></button></li>)}</ul>
        : keeps && <p className="note soft">Nothing yet. Passwords, addresses and health are never kept.</p>}
      {now && <Twice className="pick act" again="Click again to forget everything" go={() => call('forget_all')}>Forget everything</Twice>}
    </div></Fold></div>;
}
const RUNS = (j) => !['done', 'stopped', 'error'].includes(j.status);
function Job({ j, call }) {  // going on in the background
  const [, tick] = useState(0), asks = j.status === 'asking';
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 1000); return () => clearInterval(t); }, []);
  const n = Math.max(0, Math.floor(j.began ? Date.now() / 1000 - j.began : j.secs || 0));
  return <div className={'job' + (asks ? ' asks' : '')}><Icon n={asks ? 'question-bold' : 'circle-notch-bold'} /><div><p title={j.title}>{j.title}</p>{asks ? <button className="answer" onClick={() => call('open_job', j.id)}>Waiting for your answer</button> : <p>{j.step || 'Starting'}</p>}</div>
    <em>{n < 60 ? `${n} s` : `${Math.floor(n / 60)} min`}</em><button className="ib" aria-label={`Stop: ${j.title}`} title="Stop" onClick={() => call('stop_job', j.id)}><Icon n="stop-fill" /></button></div>;
}
// Settings are as tall as what is in them. When an open row does not fit under the others, they step aside until it is closed.
// Only when even that is too tall does the list scroll, and then it ends between two rows.
const FREE = { alone: false, max: null };
function useRoom(list, on) {
  const [fit, set] = useState(FREE);
  useLayoutEffect(() => {
    if (!on) { set(FREE); return; }
    const el = list.current, all = el.parentElement;
    const look = () => {
      const rows = [...el.children], open = rows.find((r) => r.classList.contains('on')), gap = parseFloat(getComputedStyle(el).getPropertyValue('--gap')) || 0;
      const tall = (r) => [...r.children].reduce((n, c) => n + (c.className !== 'more' ? c.offsetHeight : r === open ? c.firstElementChild.scrollHeight : 0), 0);
      const room = innerHeight - Math.round(TOP + SIZE * EDGE) - 14 - (all.offsetHeight - el.offsetHeight);
      let y = 0; const ends = rows.map((r) => (y += tall(r) + (r.classList.contains('gap') ? gap : 0)));
      const alone = !!open && y > room; let max = null;
      if (alone ? tall(open) > room : y > room) {
        const top = open?.getBoundingClientRect().top, inside = alone ? [...open.querySelectorAll('.pick, .own, .box, .faces, li')].map((r) => r.getBoundingClientRect().bottom - top) : ends;
        max = Math.floor(Math.max(120, ...inside.filter((v) => v <= room)));
      }
      set((was) => was.alone === alone && was.max === max ? was : { alone, max });
    };
    look(); const ro = new ResizeObserver(look); ro.observe(all); for (const r of el.children) ro.observe(r);
    addEventListener('resize', look); return () => { ro.disconnect(); removeEventListener('resize', look); };
  });
  return fit;
}
const CALLED = { apricot: 'Apricot', oat: 'Oat', butter: 'Butter', rose: 'Rose', moss: 'Moss', sky: 'Sky', slate: 'Slate', paddle: 'Paddle ears', round: 'Round ears', pointed: 'Pointed ears', floppy: 'Floppy ears', none: 'Nothing', headphones: 'Headphones', beanie: 'Beanie', bow: 'Bow tie' };
function Character({ look, idle, flip, on, toggle, pick }) {  // the real one above shows every choice at once
  const row = (key, all, show) => <div className="faces" role="radiogroup" aria-label={{ coat: 'Color', ears: 'Ears', wear: 'Wears' }[key]}>{all.map((v) => <button key={v} role="radio" aria-checked={look[key] === v} aria-label={CALLED[v]} title={CALLED[v]} onClick={() => pick({ ...look, [key]: v })}>{show(v)}</button>)}</div>;
  return <div className={'item gap' + (on ? ' on' : '')}>
    <button aria-expanded={on} onClick={toggle}><span>Character</span><em>{CALLED[look.coat]}</em><Icon n="caret-down-bold" className="car" /></button>
    <Fold on={on}><div className="picks">
      {row('coat', Object.keys(COATS), (v) => <i style={{ background: COATS[v][0] }} />)}
      {row('ears', EARS, (v) => <Still size={44} look={{ ...look, ears: v, wear: 'none' }} />)}
      {row('wear', WEARS, (v) => <Still size={44} look={{ ...look, wear: v }} mood="idle" />)}
      <button className="pick" role="switch" aria-checked={!!idle} onClick={flip}><span>Stay on screen when idle</span><b className="sw" /></button>
    </div></Fold></div>;
}
const Use = ({ name, w }) => w ? <div><p>{name}<span>{Math.round(w.utilization * 100)}%</span></p><i style={{ '--v': Math.min(1, w.utilization) }} /><p><span>Resets {new Date(w.resetsAt * 1000).toDateString() === new Date().toDateString() ? '' : new Date(w.resetsAt * 1000).toLocaleDateString([], { weekday: 'short' }) + ' '}{clock(w.resetsAt)}</span></p></div> : null;

export function Panel({ s, call, close, page, setPage }) {
  const [open, setOpen] = useState(null), [line, setLine] = useState(''), input = useRef(null), list = useRef(null), at = page === 'settings';
  const set = s.settings, tog = (k) => setOpen(open === k ? null : k), row = (k) => ({ on: open === k, toggle: () => tog(k) }), { alone, max } = useRoom(list, at);
  useEffect(() => { const f = () => input.current?.focus({ preventScroll: true }); f(); const t = setTimeout(f, 80); window.addEventListener('focus', f); return () => { clearTimeout(t); window.removeEventListener('focus', f); }; }, []);
  const run = (v) => { if (v.trim()) { close(); call('run', v.trim()); } };
  const behind = s.claude && !!line.trim(), later = () => { if (behind) { call('background', line.trim()); setLine(''); setOpen(null); setPage('tasks'); } };
  const mics = [['', 'Windows default'], ...s.mics]; if (set.microphone && !mics.some((m) => m[0] === set.microphone)) mics.push([set.microphone, set.microphone + ' (not connected)']);
  const gpt = s.chatgpt, ready = [...(s.claude ? CLAUDE : []), gpt.on && ['chatgpt', 'ChatGPT', '', '', PLAN], ...(s.cloud ? PAID : []), s.cloud && ['nemotron', 'Nemotron', 'simple commands only', '', 'Free']].filter(Boolean);
  if (ready.length && !ready.some((r) => r[0] === set.model)) ready.push([set.model, 'Not set up']);
  const jobs = (s.jobs || []).filter(RUNS), decider = set.decider || 'free';
  return <>
    <form className="row tight" onSubmit={(e) => { e.preventDefault(); run(line); }}>
      <div className="box"><input ref={input} value={line} onChange={(e) => setLine(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && e.shiftKey && behind) { e.preventDefault(); later(); } }} placeholder="Type a command" aria-label="Command" maxLength={2000} spellCheck={false} />
        {s.running ? <button type="button" className="ib send" aria-label="Stop" onClick={() => call('stop')}><Icon n="stop-fill" /></button> : line.trim() && <button className="ib send" aria-label="Run"><Icon n="arrow-up-bold" /></button>}</div>
      <button type="button" className="ib" style={{ marginLeft: 3 }} disabled={set.mode === 'key'} hidden={set.mode === 'key'} aria-label={s.listening ? 'Stop listening' : 'Start listening'} title={s.listening ? 'Stop listening' : 'Start listening'} onClick={() => call('listen', !s.listening)}><Icon n={s.listening ? 'microphone-fill' : 'microphone-slash-fill'} /></button>
      <button type="button" className={'ib' + (at ? ' on' : '')} aria-pressed={at} aria-label="Settings" title="Settings" onClick={() => { setOpen(null); setPage(at ? 'tasks' : 'settings'); }}><Icon n="gear-six-fill" /></button>
    </form>
    <div className={'later' + (behind ? ' on' : '')}><Fold on={behind}><div className="item"><button onClick={later}><Icon n="arrow-bend-down-right-bold" /><span>Do this in the background</span><em>Shift+Enter</em></button></div></Fold></div>
    {s.problem && <p className="prob" role="alert">Can't open the microphone. Pick another one in settings.</p>}
    {!at && !!jobs.length && <div className="jobs" role="group" aria-label="In the background">{jobs.slice(0, jobs.length > 4 ? 3 : 4).map((j) => <Job key={j.id} j={j} call={call} />)}{jobs.length > 4 && <p className="note soft">And {jobs.length - 3} more</p>}</div>}
    <div ref={list} className={'list' + (at ? ' set' : '') + (alone ? ' alone' : '') + (max ? ' long' : '')} key={page} style={max ? { maxHeight: max } : null}>
      {at ? <>
        <Choice name="Listen" value={set.mode} options={Object.entries(modes(set.wake[0].say))} {...row('mode')} pick={(v) => call('set', { mode: v })} />
        {set.mode !== 'key' && <Wake s={s} call={call} {...row('wake')} />}
        <Choice name="Talk key" value={set.talk_key} options={s.keys.map((k) => [k, title(k)])} {...row('key')} pick={(v) => call('set', { talk_key: v })} />
        <Choice name="Microphone" value={set.microphone || ''} options={mics} {...row('mic')} pick={(v) => call('set', { microphone: v || null })} />
        {ready.length ? <Choice gap name="Model" value={set.model} options={ready} note={s.cloud ? 'Seconds until it starts. Prices are for 1,000 replies.' : s.claude && 'Seconds until it starts.'} {...row('model')} pick={(v) => call('set', { model: v })} /> : <div className="item gap"><p className="note">Dive needs a model. Sign in or add a key below.</p></div>}
        {set.model === 'chatgpt' && gpt.on && gpt.models.length > 1 && <Choice name="ChatGPT model" value={gpt.model} options={gpt.models} {...row('gpt')} pick={(v) => call('set', { chatgpt_model: v })} />}
        {s.claude && <Choice name="Background model" value={set.background_model || 'opus'} options={BEHIND} {...row('behind')} pick={(v) => call('set', { background_model: v })} />}
        {s.claude && <Switch name="Fast mode" on={set.fast} flip={() => call('set', { fast: !set.fast })} under={set.fast && (s.fast_problem || 'Paid with usage credits, not your plan')} />}
        <Choice name="Decisions" value={decider} options={DECIDERS} under={decider !== 'off' && s.decider_problem} note="Checks if you are talking to Dive and if you are done." {...row('decide')} pick={(v) => call('set', { decider: v })} />
        <ChatGPT s={s} call={call} {...row('chatgpt')} />
        <OpenRouter s={s} call={call} {...row('openrouter')} />
        <Character look={{ coat: 'apricot', ears: 'paddle', wear: 'none', ...set.look }} {...row('look')} pick={(look) => call('set', { look })} idle={set.idle_mark} flip={() => call('set', { idle_mark: !set.idle_mark })} />
        <Memory s={s} call={call} {...row('memory')} />
        {!!s.commands.length && <div className={'item' + (open === 'commands' ? ' on' : '')}><button aria-expanded={open === 'commands'} onClick={() => tog('commands')}><span>Saved commands</span><em>{s.commands.length}</em><Icon n="caret-down-bold" className="car" /></button>
          <Fold on={open === 'commands'}><div className="picks">{s.commands.map((c) => <div className="own" key={c.name}>
            <button className="pick" title={c.about} disabled={!!c.inputs.length} onClick={() => run(c.name)}><span>{c.name}<small>{c.about}</small></span></button>
            <button className="ib" aria-label={`Delete ${c.name}`} title="Delete" onClick={() => call('forget', c.name)}><Icon n="trash-bold" /></button></div>)}</div></Fold></div>}
        {!!s.tasks.length && <div className="item"><Twice again="Click again to clear" go={() => call('clear')}>Clear history</Twice></div>}
      </> : s.tasks.length ? s.tasks.slice(0, 40).map((t, i) => <Task key={t.at} t={t} on={open === t.at} toggle={() => tog(t.at)} again={() => run(t.command)} open={() => { close(); t.report ? call('open_report', t.report) : call('open_job', t.job); }} />)
        : !ready.length ? <div className="item"><button onClick={() => { setOpen('chatgpt'); setPage('settings'); }}><span>Pick a model to start</span><Icon n="gear-six-fill" /></button></div>
        : !jobs.length && <p className="empty">Nothing done yet. Say “{set.wake[0].say}, open Notepad”.</p>}
    </div>
    {at && s.limits && s.claude && <div className="use"><Use name="5 hours" w={s.limits.five_hour} /><Use name="Week" w={s.limits.seven_day} /></div>}
  </>;
}
