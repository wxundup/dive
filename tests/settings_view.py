"""Opens Settings in a hidden window with invented data, unfolds every row and measures in the page that nothing is cut off:
no scrolling on a tall screen, everything inside the shape and the window, no text cut without an ellipsis, every control named
and reachable with Tab. At 640 high scrolling is fine, but every control and the last row must be able to come fully into view.
Rows are found by role, aria-expanded and text, so the look can change without the test changing.
python tests/settings_view.py [heights, like 1024,640] [data, like normal,worst]. Pictures go to bench/shots/settings-*.png."""
import json, os, sys, time
os.environ.setdefault("QTWEBENGINE_CHROMIUM_FLAGS", "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --mute-audio --force-prefers-reduced-motion")
import web  # tests/web.py: a page that is never on the screen
from PySide6.QtCore import QEvent, QRect, Qt, QUrl
from PySide6.QtGui import QColor, QFocusEvent, QKeyEvent

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
OUT = os.path.join(ROOT, "bench", "shots"); os.makedirs(OUT, exist_ok=True)
WIDE, HEIGHTS, SHORT = 460, (1024, 1384, 640), 640  # narrower than Dive's window can be, so the harder case

FACTS = [f"Likes example fact number {n}: the weekly report goes into the Projects folder before lunch on Friday" for n in range(1, 11)]
PHRASES = ["Hey Dive", "Good morning computer", "Wonderful Assistant Person", "Zorblax the Magnificent", "Okay little rabbit friend"]
MICS = [f"Microphone {n} (Example Studio Condenser USB Audio Device with a very long name)" for n in range(1, 13)]
COMMANDS = [f"tidy the example downloads folder and sort everything by type {n}" for n in range(1, 9)]
ABOUT = "Sorts the invented files in the example folder into folders by their type, then opens the result so it can be checked"
PROBLEMS = {"fast_problem": "Fast mode needs extra usage, which is off for this account, so tasks run at normal speed", "decider_problem": "The free daily limit is used up, so decisions are off until it resets tomorrow"}


def data(kind):
    """The messages the core would send. All invented."""
    now = time.time(); worst, empty = kind == "worst", kind == "empty"
    mics = [] if empty else [[m + ", MME", m] for m in (MICS if worst else ["Microphone (Yeti Orb)", "Headset (Buds)"])]
    cmds = [] if empty else [dict(name=n, about=ABOUT if worst else "Opens mail and the music player", inputs=[], script=False) for n in (COMMANDS if worst else ["morning setup", "tidy downloads"])]
    memory = dict(about=[] if empty else FACTS if worst else FACTS[:2], habits=[] if empty else ["Opens the example mail app first thing"] * (6 if worst else 1), recent=[] if empty else ["Wrote a shopping list"] * (8 if worst else 1))
    wake = [dict(say=p, heard=["zor blacks", "so black", "sore blacks"] if worst else []) for p in (PHRASES if worst else PHRASES[:1])]
    settings = dict(mode="wake", talk_key="right ctrl", microphone=mics[0][0] if mics else None, idle_mark=True, model="haiku", wake=wake,
                    fast=worst, background_model="auto" if worst else "opus", decider="free", memory=not empty, look=dict(coat="sky", ears="paddle", wear="none"))
    gpt = dict(on=worst, busy=False, email="a.very.long.invented.address.for.testing@subdomain.example.com" if worst else "", models=[[f"m{i}", f"Invented GPT model with a long name {i}"] for i in range(6)] if worst else [], model="m0" if worst else "")
    extra = dict(PROBLEMS) if worst else dict(fast_problem=None, decider_problem=None)
    return [dict(type="settings", settings=settings, keys=["right ctrl", "right alt", "caps lock", "f8", "f9", "f10"], mics=mics, cloud=not empty, claude=not empty, chatgpt=gpt, commands=cmds, memory=memory,
                 notes=dict(wake="“Stop” comes up too often in normal talk. Pick a rarer word", openrouter="OpenRouter does not know this key, so it was not saved. Check it and paste it again") if worst else {}, **extra),
            dict(type="listening", on=True, problem=None),
            dict(type="limits", windows=None if empty else dict(five_hour=dict(utilization=.16, resetsAt=now + 7000), seven_day=dict(utilization=1.0 if worst else .67, resetsAt=now + 180000))),
            dict(type="history", tasks=[] if empty else [dict(at=now - 300, command="Write a shopping list", steps=[], result="Done", status="done", secs=3.1)]),
            dict(type="state", phase="idle", text="", hint="", running=False)]


def expected(kind):
    """What has to be somewhere in Settings when the data holds it."""
    if kind == "empty": return {}
    worst = kind == "worst"
    out = {"microphones": MICS if worst else ["Microphone (Yeti Orb)", "Headset (Buds)"], "saved commands": COMMANDS if worst else ["morning setup", "tidy downloads"],
           "memory facts": FACTS if worst else FACTS[:2], "wake phrases": PHRASES if worst else PHRASES[:1]}
    if worst: out["why fast mode or decisions are off"] = list(PROBLEMS.values())
    return out


JS = r"""
window.__t = (() => {
  const shape = () => document.querySelector('[role=status][aria-live=polite]');
  const CONTROL = 'button, input, select, textarea, a[href], summary, [role=switch], [role=radio], [role=checkbox], [role=slider], [role=button], [tabindex]:not([tabindex="-1"])';
  const css = (e) => getComputedStyle(e), box = (e) => e.getBoundingClientRect(), r = Math.round;
  const scrolls = (e) => /auto|scroll/.test(css(e).overflowY);
  const clips = (e) => { const c = css(e); return c.overflowX !== 'visible' || c.overflowY !== 'visible'; };
  const clippers = (e, self) => { const out = [], s = shape(); for (let a = self ? e : e.parentElement; a && a !== s.parentElement; a = a.parentElement) if (clips(a)) out.push(a); return out; };
  const shown = (e) => {
    if (e.closest('[inert], [hidden], [aria-hidden=true]')) return false;
    const c = css(e), b = box(e); if (c.visibility === 'hidden' || c.display === 'none' || b.width < 1 || b.height < 1) return false;
    return !clippers(e).some((a) => a.clientHeight < 1);  // a folded row
  };
  const all = () => [shape(), ...shape().querySelectorAll('*')].filter((e) => e instanceof HTMLElement && shown(e));
  const words = (e) => (e.getAttribute('aria-label') || e.innerText || e.getAttribute('placeholder') || '').trim().replace(/\s+/g, ' ').slice(0, 46);
  const tell = (e) => e.tagName.toLowerCase() + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\s+/).join('.') : '') + ' "' + words(e) + '"';
  const name = (e) => (e.getAttribute('aria-label') || (e.getAttribute('aria-labelledby') || '').split(' ').map((i) => document.getElementById(i)?.textContent || '').join('') || (e.labels && [...e.labels].map((l) => l.textContent).join('')) || e.textContent || e.getAttribute('title') || '').trim();
  const controls = () => all().filter((e) => e.matches(CONTROL) && !e.disabled);
  // how far e sticks out of the window and of everything around it that cuts, in pixels
  function out(e, scrolling) {
    const b = box(e); let worst = 0, by = '';
    const inside = (o, what, down) => { const d = Math.max(o.left - b.left, b.right - o.right, down ? o.top - b.top : 0, down ? b.bottom - o.bottom : 0); if (d > worst) { worst = d; by = what; } };
    const up = clippers(e), moving = scrolling && up.some(scrolls);
    inside({ left: 0, top: 0, right: innerWidth, bottom: innerHeight }, 'the window', !moving);
    let past = false;  // inside a list that scrolls, what is above and below is only out of view
    for (const a of up) { past = past || (scrolling && scrolls(a)); inside(box(a), tell(a), !past); }
    if (e !== shape()) inside(box(shape()), 'the shape', !moving);
    return worst > 1 ? [r(worst), by] : null;
  }
  function measure(scrolling) {
    const s = shape(), els = all(), sb = box(s), m = { shape: [r(sb.left), r(sb.top), r(sb.width), r(sb.height)], win: [innerWidth, innerHeight], scroll: [], outside: [], cut: [], unnamed: [], over: 0, text: '' };
    for (const e of els) {
      const c = css(e), d = e.scrollHeight - e.clientHeight;
      if (e.clientHeight && clips(e) && !e.matches('input') && c.webkitLineClamp === 'none') {
        if (!(scrolling && scrolls(e))) { m.over = Math.max(m.over, d); if (d > 1) m.scroll.push(`${tell(e).split(' "')[0]} scrollHeight ${e.scrollHeight} > clientHeight ${e.clientHeight}`); }
      }
      const o = out(e, scrolling); if (o) m.outside.push(`${tell(e)} sticks ${o[0]} px out of ${o[1].split(' "')[0]}`);
      for (const n of e.childNodes) {
        if (n.nodeType !== 3 || !n.textContent.trim()) continue;
        m.text += n.textContent + '\n';
        const g = document.createRange(); g.selectNodeContents(n);
        const clamp = clippers(e, true).find((a) => css(a).webkitLineClamp !== 'none');
        for (const t of g.getClientRects()) {
          if (clamp && t.top + t.height / 2 > box(clamp).bottom) continue;  // a line the clamp leaves out behind its ellipsis
          let cut = 0, past = false;
          for (const a of clippers(e, true)) {
            const ac = css(a), ab = box(a); past = past || (scrolling && scrolls(a));
            if (ac.textOverflow !== 'ellipsis') cut = Math.max(cut, t.right - ab.right, ab.left - t.left);
            else break;  // the ellipsis says there is more
            if (!past && ac.webkitLineClamp === 'none') cut = Math.max(cut, t.bottom - ab.bottom - 1, ab.top - t.top - 1);
          }
          cut = Math.max(cut, t.right - sb.right, sb.left - t.left) > 1 && !clippers(e, true).some((a) => css(a).textOverflow === 'ellipsis') ? Math.max(cut, t.right - sb.right, sb.left - t.left) : cut;
          if (cut > 1) { m.cut.push(`"${n.textContent.trim().slice(0, 46)}" loses ${r(cut)} px`); break; }
        }
      }
      if (e.matches('input[placeholder]') && !e.value) {
        const x = document.createElement('canvas').getContext('2d'); x.font = `${c.fontWeight} ${c.fontSize} ${c.fontFamily}`;
        const w = x.measureText(e.placeholder).width, room = e.clientWidth - parseFloat(c.paddingLeft) - parseFloat(c.paddingRight);
        if (w > room + 1 && c.textOverflow !== 'ellipsis') m.cut.push(`placeholder "${e.placeholder}" needs ${r(w)} px, has ${r(room)}`);
      }
      for (const a of ['title', 'aria-label']) if (e.getAttribute(a)) m.text += e.getAttribute(a) + '\n';
    }
    controls().forEach((e) => { if (!name(e)) m.unnamed.push(tell(e) + ' ' + e.outerHTML.slice(0, 80)); });
    return m;
  }
  const tag = () => controls().map((e) => [id(e), tell(e)]);
  let next = 0;
  const id = (e) => (e.dataset.tid ||= 't' + ++next);
  const at = () => { const e = document.activeElement; return e && e !== document.body ? id(e) : ''; };
  const settle = () => [...document.querySelectorAll('*')].forEach((e) => { if (e.scrollTop && !scrolls(e)) e.scrollTop = 0; });
  // at a low window: bring each control into view by scrolling only what is made to scroll
  function reach() {
    const bad = [];
    for (const e of controls()) {
      settle();
      for (const a of clippers(e).filter(scrolls)) { const b = box(e), ab = box(a); if (b.bottom > ab.bottom) a.scrollTop += b.bottom - ab.bottom + 1; if (box(e).top < ab.top) a.scrollTop -= ab.top - box(e).top + 1; }
      const o = out(e, false); if (o) bad.push(`${tell(e)} sticks ${o[0]} px out of ${o[1].split(' "')[0]}`);
    }
    for (const a of all().filter(scrolls)) a.scrollTop = 0;
    return bad;
  }
  function last() {
    settle(); for (const a of all().filter(scrolls)) a.scrollTop = a.scrollHeight;
    const rows = all().filter((e) => e.matches(CONTROL) || [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()));
    const low = rows.reduce((a, b) => box(b).bottom > box(a).bottom ? b : a);
    // the lowest control or text, and everything it shares that bottom line with
    const bad = rows.filter((e) => box(e).bottom > box(low).bottom - 24).map((e) => [e, out(e, false)]).filter((x) => x[1]).map(([e, o]) => `${tell(e)} sticks ${o[0]} px out`);
    const res = { name: words(low), bottom: r(box(low).bottom), shape: r(box(shape()).bottom), bad };
    return res;
  }
  const rows = () => all().filter((e) => e.matches('[aria-expanded]')).map((e) => (e.querySelector('span')?.textContent || words(e)).trim());
  const find = (n) => all().find((e) => e.matches('[aria-expanded]') && (e.querySelector('span')?.textContent || words(e)).trim() === n);
  return { measure, tag, at, rows, reach, last, settle,
    expanded: (n) => find(n)?.getAttribute('aria-expanded') ?? null,
    open: (n) => { const e = find(n); if (!e) return false; if (e.getAttribute('aria-expanded') !== 'true') e.click(); return true; },
    gear: () => (document.querySelector('[aria-label=Settings]') || document.querySelector('[title=Settings]'))?.click(),
    still: () => shape() ? [...shape().querySelectorAll('*')].map((e) => { const b = box(e); return r(b.top) + ',' + r(b.height); }).join(';') + '|' + r(box(shape()).height) : '' };
})();
"""


class Case:
    def __init__(self, high, kind):
        self.high, self.kind, self.scrolling = high, kind, high <= SHORT
        self.p = web.Page(QUrl.fromLocalFile(os.path.join(ROOT, "ui", "index.html")).toString(), WIDE, high)
        self.p.v.page().setBackgroundColor(QColor("#221d2b"))
        for _ in range(100):
            web.spin(100)
            if self.p.js("!!(window.receive && document.querySelector('[role=status][aria-live=polite]'))"): break
        else: raise RuntimeError("the page did not start: is ui/app.js built?")
        self.p.js("window.__errors=[]; addEventListener('error', (e) => __errors.push(e.message))")
        for m in data(kind): self.p.js(f"window.receive({json.dumps(m)})")
        self.p.js(JS)
        self.settings()

    def errors(self): return list(dict.fromkeys(e for e in (self.p.js("(window.__errors || []).join('\\n')") or "").split("\n") if e))

    def t(self, call):
        """A call into the page's helper. Answers travel as JSON, because Qt does not hand lists back as they are."""
        out = self.p.js(f"JSON.stringify(window.__t.{call} ?? null)")
        if not out: raise RuntimeError(f"the page did not answer {call}")
        return json.loads(out)

    def wait(self):
        last = None
        for _ in range(40):
            web.spin(90); now = self.t("still()")
            if now == last: return
            last = now

    def settings(self):
        """Settings freshly opened, with every row folded."""
        self.p.js("window.receive({type:'open'})"); self.wait(); self.t("gear()"); self.wait()

    def tab(self):
        """Presses Tab round the panel. Returns the controls it never got to."""
        want = dict(self.t("tag()"))
        self.p.v.setFocus(); web.qt.sendEvent(self.p.to(), QFocusEvent(QEvent.FocusIn))
        self.p.js("document.querySelector('[role=status][aria-live=polite] input')?.focus()")
        at = self.t("at()"); got = {at}
        for i in range(len(want) * 2 + 10):
            for kind in (QEvent.KeyPress, QEvent.KeyRelease): web.qt.sendEvent(self.p.to(), QKeyEvent(kind, Qt.Key_Tab, Qt.NoModifier, "\t"))
            end = time.time() + .15
            while True:  # the key goes to the page's own process: wait until focus has moved before pressing again
                web.spin(3); now = self.t("at()")
                if now != at or time.time() > end: break
            at = now; got.add(at)
            if set(want) <= got: break
        self.p.js("document.activeElement?.blur()"); self.t("settle()")
        return [v for k, v in want.items() if k not in got], len(want)

    def run(self):
        found = {k: [] for k in ("scroll", "outside", "cut", "unnamed", "tab", "open", "reach")}
        seen, over, tallest, most, states, pictured = "", 0, 0, 0, 0, None
        rows = self.t("rows()")
        for row in [None] + rows:
            where = row or "all folded"
            if row:
                if not self.t(f"open({json.dumps(row)})"):
                    self.settings()
                    if not self.t(f"open({json.dumps(row)})"): found["open"].append(f"{row}: the row is gone"); continue
                self.wait()
                if self.t(f"expanded({json.dumps(row)})") == "false": found["open"].append(f"{row}: stays folded")
            self.t("settle()")
            m = self.t(f"measure({json.dumps(self.scrolling)})"); states += 1
            for k in ("scroll", "outside", "cut", "unnamed"): found[k] += [f"{where}: {x}" for x in m[k]]
            seen += m["text"]; over = max(over, m["over"]); x, y, w, h = m["shape"]
            if y + h > self.high or x < 0 or x + w > m["win"][0]: found["outside"].append(f"{where}: the shape itself, {w}x{h} at {x},{y}, leaves the window")
            bad = sum(len(m[k]) for k in ("scroll", "outside", "cut"))
            missed, total = self.tab(); most = max(most, total)
            found["tab"] += [f"{where}: {x}" for x in missed]
            if self.scrolling: found["reach"] += [f"{where}: {x}" for x in self.t("reach()")]
            end = self.t("last()") if self.scrolling else None
            if end: found["reach"] += [f"{where}, scrolled to the end: {x}" for x in end["bad"]]
            if not row: folded = (w, h, end)
            tallest = max(tallest, h)
            if pictured is None or (bad, h) > pictured[0]:  # the picture shows the worst moment of this case
                self.wait(); pictured = ((bad, h), self.p.v.grab(), where, y + h, row)
        shot = os.path.join(OUT, f"settings-{self.high}-{self.kind}.png")
        im = pictured[1]; k = im.devicePixelRatio()
        im.copy(QRect(0, 0, im.width(), int(min(self.high, pictured[3] + 28) * k))).save(shot)
        return rows, found, seen, dict(over=over, tallest=tallest, most=most, states=states, folded=folded, shot=shot, shown=pictured[2])


def report(ok, name, detail):
    print("PASS" if ok else "FAIL", name, "|", detail, flush=True); return ok


def main():
    heights = [int(h) for h in sys.argv[1].split(",")] if len(sys.argv) > 1 else HEIGHTS
    kinds = sys.argv[2].split(",") if len(sys.argv) > 2 else ("normal", "empty", "worst")
    good = []
    for high in heights:
        for kind in kinds:
            case = Case(high, kind); tag = f"{high} {kind}:"
            try: rows, found, seen, n = case.run()
            except RuntimeError as e: rows, found, broke = None, None, str(e)
            errors = case.errors()
            good.append(report(not errors and rows is not None, f"{tag} the page runs", "; ".join(e.split(";")[0] for e in errors[:2]) if errors else "no script errors" if rows is not None else broke))
            if rows is None:
                case.p.v.close(); case.p.v.deleteLater(); web.spin(50); continue
            few = lambda k: f"{len(found[k])} found: " + "; ".join(list(dict.fromkeys(found[k]))[:4])
            fw, fh, end = n["folded"]
            good.append(report(len(rows) >= 4 and not found["open"], f"{tag} rows unfold", f"{len(rows)} rows ({', '.join(rows)}), {n['states']} states" + (f"; {few('open')}" if found["open"] else "")))
            if high > SHORT: good.append(report(not found["scroll"], f"{tag} nothing scrolls", few("scroll") if found["scroll"] else f"largest scrollHeight - clientHeight {n['over']} px"))
            good.append(report(not found["outside"], f"{tag} all inside the shape and window", few("outside") if found["outside"] else f"shape {fw} px wide, {fh} px folded, up to {n['tallest']} px, window {WIDE}x{high}"))
            good.append(report(not found["cut"], f"{tag} no text cut without an ellipsis", few("cut") if found["cut"] else f"0 cut in {n['states']} states"))
            good.append(report(not found["unnamed"], f"{tag} every control has a name", few("unnamed") if found["unnamed"] else f"up to {n['most']} controls"))
            good.append(report(not found["tab"], f"{tag} Tab reaches every control", few("tab") if found["tab"] else f"up to {n['most']} of {n['most']} reached"))
            if high <= SHORT: good.append(report(not found["reach"], f"{tag} last row and every control come fully into view", few("reach") if found["reach"] else f"last row \"{end['name']}\" ends at {end['bottom']} px, shape at {end['shape']} px"))
            if kind != "empty":
                meters = [w for w in ("5 hours", "Week", "Resets") if w not in seen]
                good.append(report(not meters, f"{tag} usage meters shown", f"missing {meters}" if meters else "5 hours, Week, Resets"))
            for what, items in expected(kind).items():
                gone = [i for i in items if i not in seen]
                good.append(report(not gone, f"{tag} {what} shown", f"{len(items) - len(gone)} of {len(items)}"))
            print(f"     picture: {n['shot']} ({n['shown']})", flush=True)
            case.p.v.close(); case.p.v.deleteLater(); web.spin(50)
    print(f"{sum(good)} of {len(good)} checks passed", flush=True)
    sys.stdout.flush(); os._exit(0 if all(good) else 1)


if __name__ == "__main__":
    main()
