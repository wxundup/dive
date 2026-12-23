"""Writes crates/reflex/tests/golden/films/: the games of tests/reflexes.py, played by reflex.py on a clock of its own. A film holds every picture the reflex got,
so that Rust gets the same ones and has to press the same keys at the same time. After that many small programs look at the same films.
reflex_films.py                  the files of the repo
reflex_films.py <folder> <seed>  another set, for a check by hand (DIVE_WIDE=<folder> cargo test -p dive-reflex)"""
import bz2, json, os, re, struct, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.dirname(os.path.dirname(HERE)), os.path.dirname(HERE)]
import numpy as np
import reflex, reflexes

class Clock:
    t = 100.0
    def perf_counter(self): return self.t
    def sleep(self, s): self.t += s
clock = reflex.time = reflexes.time = Clock()

SECS = dict(snake=9, retro=8, catch=6, targets=6, dodge=8, flap=7, runner=7, green=6, pong=6, tiles=3)
MORE = dict(green="def step(s):\n    if share(300,200,900,400,'green') > .5: click(640,400); s['n'] = s.get('n',0)+1; log(secs())",
            pong="def step(s):\n    m = moving('white',300,160,990,740)\n    p = find('white',995,150,1030,750)\n    if not m or not p: return None\n    want = m[0][1] + (m[0][3]*(1000-m[0][0])/m[0][2] if m[0][2] > 50 else 0)\n    d = want - p[0][1]\n    if d > 15: release('w'); hold('s')\n    elif d < -15: release('s'); hold('w')\n    else: release('w'); release('s')\n    log(m[0])",
            tiles="def step(s):\n    if secs() < s.get('t', 0): return None\n    t = [q for q in find('black',441,101,839,799,400) if q[1] > 150]\n    if t: q = max(t, key=lambda q: q[1]); click(q[0], q[1]); s['t'] = secs() + .06")
B = "{0},{1},{2},{3}"
PROBES = [f"def step(s):\n    s['n'] = s.get('n', 0) + 1\n    if s['n'] % 5 == 0: log({what})" for what in (
    f"find('red',{B})", f"find('green',{B},20)[:4]", f"[q for c in ('blue','yellow','white','gray') for q in find(c,{B})[:2]]", f"moving('red',{B})", f"moving('blue',{B})", f"[moving(c,{B})[:1] for c in ('yellow','green','black','white')]",
    f"coming('green',{B},{{4}})", f"[coming(c,{B},{{4}},w) for c in ('yellow','red','gray') for w in ('left','right')]", f"coming('brown',{B},{{5}},'up'), coming('orange',{B},{{5}},'down')", f"lanes('orange',{B},5)", f"lanes('gray',{B},7), lanes('red',{{0}},{{5}},{{2}},{{3}},3)",
    f"gap('green',{B})", f"gap('yellow',{B}), gap('red',{{0}},{{5}},{{2}},{{3}})", f"[share({B},c) for c in ('green','red','black','orange','white','blue')]", f"[[(k, v) for k, v in c.items()] for c in cells({B},4,3)[1]]", f"[c.get('blue',0) for r in cells({B},17,15) for c in r if c.get('blue',0)][:25]",
    f"color({{4}},{{5}}), color({{0}}+20,{{1}}+20)", f"snake({B},17,15,'yellow','red')", f"snake({B},10,10,'red','orange')")]
PROBES += ["def step(s):\n    x = find('red'); y = find('blue'); s['n'] = s.get('n', 0) + 1\n    if s['n'] % 6 == 0: press('up' if x and y and x[0][0] > y[0][0] else 'down')\n    if s['n'] % 11 == 0: hold('left')\n    if s['n'] % 17 == 0: release('left')\n    if x: move(x[0][0], x[0][1])\n    if s['n'] > 120: return str(secs())",
           "def step(s): log(me, len(find('white')), secs())\n"]

class Noise(reflexes.Game):
    """No game: things in every color that cross each other, with noise over them and edges that are not straight."""
    BOX = (30, 20, 230, 170)
    def setup(self): c = np.random.default_rng(int(self.r.random() * 1e9)); self.c = c; self.all = [(c.integers(0, 256, 3), c.uniform(0, 260), c.uniform(0, 190), c.uniform(-90, 90), c.uniform(-90, 90), c.integers(4, 40), c.integers(4, 40), c.random() < .5) for _ in range(26)]; self.t0 = clock.t
    def key(self, k, down): pass
    def click(self, x, y): pass
    def grab(self, box):
        p = np.full((190, 260, 3), 236, np.uint8); y, x = np.mgrid[:190, :260]; t = clock.t - self.t0
        for c, cx, cy, vx, vy, w, h, flat in self.all:
            X, Y = (cx + vx * t) % 260, (cy + vy * t) % 190; p[(abs(x - X) < w / 2) & (abs(y - Y) < h / 2) if flat else ((x - X) / w) ** 2 + ((y - Y) / h) ** 2 < .25] = c
        dots = self.c.random((190, 260)) < .02; p[dots] = self.c.integers(0, 256, (int(dots.sum()), 3)); return p[box[1]:box[3], box[0]:box[2]]
SECS["noise"], MORE["noise"] = .8, "def step(s): log(find('red')[:3], moving('blue')[:3])"
PLAIN = re.compile(r"np\.float64\(([^()]*)\)")

class Film:
    """Pictures as what changed since the one before."""
    def __init__(self): self.raw, self.last, self.n = bytearray(), np.zeros((0, 0, 3), np.uint8), 0
    def add(self, px, area):
        old = self.last if self.last.shape == px.shape else np.zeros_like(px)
        ys, xs = np.nonzero((old != px).any(-1)); l, t, r, b = (int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1) if len(xs) else (0, 0, 0, 0)
        self.raw += struct.pack("<8h", *area, l, t, r, b) + px[t:b, l:r].tobytes(); self.last = px.copy(); self.n += 1; return self.n - 1

def run(grab, body, code, box, secs, me, avoid=()):
    clock.t, did = 100.0, []
    class Hands:
        def key(self, k, down): did.append(f"{k} {'down' if down else 'up'} {clock.t:.3f}"); body and body.key(k, down)
        def click(self, x, y): did.append(f"click {x:.3f} {y:.3f} {clock.t:.3f}"); body and body.click(x, y)
        def move(self, x, y): did.append(f"move {x:.3f} {y:.3f} {clock.t:.3f}")
        def check(self): pass
        def front(self): return True
    r = reflex.Reflex(grab, Hands(), lambda x, y: (float(x), float(y)), avoid)
    try: told = PLAIN.sub(r"\1", r.run(code, box, secs, (0, 0, reflexes.W, reflexes.H), me))
    except (reflex.Refused, ArithmeticError, LookupError, TypeError, ValueError) as e: return f"! {e}", did, None
    return told, did, r.strip()

if __name__ == "__main__":
    out, seed = (sys.argv[1], int(sys.argv[2])) if len(sys.argv) > 1 else (os.path.join(HERE, "..", "..", "crates", "reflex", "tests", "golden", "films"), 0)
    os.makedirs(out, exist_ok=True); every = []
    for name, G in {**reflexes.GAMES, "noise": Noise}.items():
        clock.t = 100.0; g, film, shots, runs = G(seed), Film(), [], []; code = {**reflexes.OWN, **MORE}[name]; box = list(G.BOX)
        def live(area): clock.t += .02; px = g.grab(area).copy(); film.add(px, area); shots.append(px); return px
        def again(area):
            clock.t += .02; k[0] += 1; return shots[min(k[0], len(shots)) - 1]
        def keep(code, secs, me, told, did, strip): runs.append(dict(code=code, secs=secs, me=me, told=told, did=did, strip=strip and film.add(np.asarray(strip), (0, 0, *strip.size))))
        l, t, r, b = box; me = [l + 60, t + 200, l + 110, t + 260]
        keep(code, SECS[name], me, *run(live, g, code, box, SECS[name], me)); score = g.score
        for p in PROBES:
            k = [0]; p = p.format(l, t, r, b, (l + r) // 2, (t + b) // 2) if "{0}" in p else p; keep(p, 2.5, me, *run(again, None, p, box, 2.5, me))
        things = [[i, reflex.things(shots[i])] for i in range(0, len(shots), max(1, len(shots) // 8))]
        with open(os.path.join(out, name + ".bz2"), "wb") as f: f.write(bz2.compress(bytes(film.raw), 9))
        every.append(dict(name=name, box=box, frames=len(shots), runs=runs, things=things)); print(name, "score", score, len(shots), "pictures", os.path.getsize(os.path.join(out, name + ".bz2")) // 1024, "KB", runs[0]["told"][:120], sum(x["strip"] is not None for x in runs), "strips")
    with open(os.path.join(out, "films.json"), "w", encoding="utf-8", newline="\n") as f: json.dump(every, f, ensure_ascii=False, indent=0, separators=(",", ":"))
