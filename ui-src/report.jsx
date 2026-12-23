// A finished piece of research as a page of its own. research.py puts the findings and this script into one file.
import { createRoot } from 'react-dom/client';
import { Picture } from './card.jsx';

const r = JSON.parse(document.getElementById('data').textContent);
const site = (u) => new URL(u).hostname.replace(/^www\./, '');
const Link = ({ n }) => { const s = r.sources[n - 1]; return <a href={s.url} target="_blank" rel="noreferrer noopener">{s.who || site(s.url)}{s.year && <span> {s.year}</span>}</a>; };
const Beside = ({ of }) => <aside aria-label="Sources">{of.map((n) => <Link key={n} n={n} />)}</aside>;
const Figure = ({ f }) => <section className="figure"><div><h2>{f.title}</h2><Picture v={f.view} W={600} FW={600} FH={560} />{f.text && <p>{f.text}</p>}</div><Beside of={f.sources} /></section>;

function Report() {
  const read = r.sources.filter((s) => s.read).length;
  return <main>
    <header><h1>{r.title}</h1><p>{r.answer}</p></header>
    {r.diagram && <Figure f={r.diagram} />}
    {r.chart && <Figure f={r.chart} />}
    {r.findings.map((f, i) => <section key={i}><div><h2>{f.head}</h2><p>{f.text}</p></div><Beside of={f.sources} /></section>)}
    {!!r.unsure.length && <section><div><h2>What is still open</h2><ul>{r.unsure.map((u, i) => <li key={i}>{u}</li>)}</ul></div></section>}
    <section className="all"><div><h2>Sources</h2><ol>{r.sources.map((s, i) => <li key={i}><a href={s.url} target="_blank" rel="noreferrer noopener">{s.title}</a><span>{[s.who, s.year, site(s.url), !s.read && 'only seen as a search result'].filter(Boolean).join(', ')}</span></li>)}</ol></div></section>
    <footer>You asked: “{r.question}” Dive read {read} {read === 1 ? 'page' : 'pages'} in full on {new Date(r.at * 1000).toLocaleString([], { dateStyle: 'long', timeStyle: 'short' })}. A model wrote this summary, so open a source before you rely on a number.</footer>
  </main>;
}
createRoot(document.getElementById('root')).render(<Report />);
