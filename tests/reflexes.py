"""Real-time games that move on while Dive looks at them, drawn here in the colors of the ones people play. Nothing real is touched.
reflexes.py own [times]             the runner with hand-written reflexes: reaction time, and whether it wins
reflexes.py agent haiku|glm <game>  the whole agent, with a second go after "play it again"
reflexes.py haiku|luna|glm [game]   every game starts when the reflex does. The model gets one screenshot and has to write the reflex itself, with up to 3 tries"""
import base64, io, os, random, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import numpy as np
from PIL import Image, ImageDraw
import reflex
W, H = 1280, 900

class Game:
    """The picture is one screen refresh behind, as on a real display."""
    LAG = .017
    def __init__(self, seed): self.r = random.Random(seed); self.t = time.perf_counter(); self.over = False; self.score = 0; self.down = set(); self.old = []; self.setup()
    def picture(self):
        now = time.perf_counter(); self.advance(now); im = Image.new("RGB", (W, H), "#111"); self.draw(ImageDraw.Draw(im), now); self.old.append((now, np.asarray(im)))
        while len(self.old) > 1 and self.old[1][0] <= now - self.LAG: self.old.pop(0)
        return self.old[0][1]
    def grab(self, box): p = self.picture(); return p[box[1]:box[3], box[0]:box[2]]
    def key(self, k, down): self.advance(time.perf_counter()); (self.down.add if down else self.down.discard)(k); down and self.hit(k)
    def hit(self, k): pass
    def click(self, x, y): self.advance(time.perf_counter()); self.tap(x, y)
    def tap(self, x, y): pass
    def move(self, x, y): pass
    def check(self): pass
    def front(self): return True

class Snake(Game):  # 17 by 15 squares of 35 px, a step every 135 ms, moving smoothly. Starts with the first key
    say, want, BOX = "Play this snake game and get to five", 5, (400, 200, 995, 725)
    def setup(self): self.body = [(4, 7), (3, 7), (2, 7), (1, 7)]; self.dir = None; self.next = []; self.apple = (12, 7); self.stepped = 0
    def hit(self, k):
        d = {"left": (-1, 0), "right": (1, 0), "up": (0, -1), "down": (0, 1), "a": (-1, 0), "d": (1, 0), "w": (0, -1), "s": (0, 1)}.get(k)
        if not d or self.over: return
        if self.dir is None:
            if d != (-1, 0): self.dir = d; self.stepped = time.perf_counter()
        elif len(self.next) < 2: self.next.append(d)
    def advance(self, now):
        while self.dir and not self.over and now - self.stepped >= .135:
            self.stepped += .135; h = self.ahead(); self.body.insert(0, h)  # it arrives in the square it was moving to, and only then turns
            if h == self.apple: self.score += 1; self.apple = self.r.choice([(c, r) for c in range(17) for r in range(15) if (c, r) not in self.body])
            else: self.body.pop()
            while self.next:
                d = self.next.pop(0)
                if d[0] != -self.dir[0] or d[1] != -self.dir[1]: self.dir = d; break
            self.crash()
    def ahead(self): return self.body[0][0] + self.dir[0], self.body[0][1] + self.dir[1]
    def crash(self): h = self.ahead(); self.over = not (0 <= h[0] < 17 and 0 <= h[1] < 15) or h in self.body[:-1]
    def draw(self, d, now):
        x0, y0 = self.BOX[:2]; d.rectangle((370, 120, 1025, 755), fill="#578a34"); d.rectangle((370, 120, 1025, 170), fill="#4a752c"); d.text((420, 140), str(self.score), fill="white")
        for r in range(15):
            for c in range(17): d.rectangle((x0 + c * 35, y0 + r * 35, x0 + c * 35 + 34, y0 + r * 35 + 34), fill="#aad751" if (r + c) % 2 == 0 else "#a2d149")
        ax, ay = x0 + self.apple[0] * 35 + 17, y0 + self.apple[1] * 35 + 18; d.ellipse((ax - 13, ay - 12, ax + 13, ay + 13), fill="#e7471d"); d.ellipse((ax - 2, ay - 17, ax + 8, ay - 11), fill="#6aaa3a")
        f = min(1, (now - self.stepped) / .135) if self.dir and not self.over else 1; mid = lambda c: (x0 + c[0] * 35 + 17.5, y0 + c[1] * 35 + 17.5)
        nxt = (self.body[0][0] + (self.dir or (1, 0))[0], self.body[0][1] + (self.dir or (1, 0))[1]); go = lambda a, b, k: (a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k)
        pts = [go(mid(self.body[0]), mid(nxt), f if self.dir and not self.over else 0)] + [mid(c) for c in self.body[:-1]] + [go(mid(self.body[-1]), mid(self.body[-2]), f if self.dir else 0)]
        d.line(pts, fill="#4674e9", width=28, joint="curve")
        for p in pts: d.ellipse((p[0] - 14, p[1] - 14, p[0] + 14, p[1] + 14), fill="#4674e9")
        dx, dy = self.dir or (1, 0); near = abs(self.apple[0] - self.body[0][0]) + abs(self.apple[1] - self.body[0][1]) < 3; wide = 21 if near else 16; hx, hy = pts[0][0] + dx * 7, pts[0][1] + dy * 7
        d.ellipse((hx - wide, hy - wide, hx + wide, hy + wide), fill="#4674e9")  # the real one has a big head and opens its mouth near food, which spills into the squares beside it
        for s in (-1, 1): ex, ey = pts[0][0] - dy * 9 * s, pts[0][1] - dx * 9 * s; d.ellipse((ex - 6, ey - 6, ex + 6, ey + 6), fill="white"); d.ellipse((ex - 3 + dx * 2, ey - 3 + dy * 2, ex + 3 + dx * 2, ey + 3 + dy * 2), fill="#1c3a8a")
        if self.over: d.rectangle((560, 300, 840, 600), fill="#4dc1f9"); d.text((660, 520), "Play again", fill="white")

class Catch(Game):  # a paddle that has to be under each falling ball. Arrow keys, held down
    say, want, BOX = "Play this game, catch six balls with the paddle using the arrow keys", 6, (300, 100, 980, 800)
    def setup(self): self.x = 640.; self.new(); self.last = time.perf_counter()
    def new(self): self.bx, self.by, self.vx = self.r.uniform(330, 950), 120., self.r.uniform(-220, 220)
    def advance(self, now):
        dt = min(.1, now - self.last); self.last = now
        if self.over: return
        self.x += ((("right" in self.down) or ("d" in self.down)) - (("left" in self.down) or ("a" in self.down))) * 900 * dt; self.x = min(925, max(355, self.x)); self.by += 520 * dt; self.bx += self.vx * dt
        if not 316 < self.bx < 964: self.vx = -self.vx; self.bx = min(964, max(316, self.bx))
        if self.by > 750:
            if abs(self.bx - self.x) < 68: self.score += 1; self.new()
            else: self.over = True
    def draw(self, d, now): d.rectangle(self.BOX, fill="#20242c", outline="#eee"); d.ellipse((self.bx - 14, self.by - 14, self.bx + 14, self.by + 14), fill="#f4d03f"); d.rectangle((self.x - 55, 762, self.x + 55, 778), fill="#3fa9f5"); d.text((320, 110), f"Caught {self.score}", fill="white"); self.over and d.text((600, 400), "GAME OVER", fill="white")

class Targets(Game):  # each target is there for 0.45 s
    say, want, BOX = "Click ten of these red targets, they vanish quickly", 10, (240, 100, 1040, 800)
    def setup(self): self.at = None; self.due = time.perf_counter() + .4; self.missed = 0
    def advance(self, now):
        if self.at and now - self.since > .45: self.at = None; self.missed += 1; self.due = now + .25; self.over = self.missed >= 5
        if not self.at and now >= self.due and not self.over: self.at = (self.r.randint(290, 990), self.r.randint(150, 750)); self.since = now
    def tap(self, x, y):
        if self.at and (x - self.at[0]) ** 2 + (y - self.at[1]) ** 2 < 28 ** 2: self.score += 1; self.at = None; self.due = time.perf_counter() + .25
    def draw(self, d, now):
        d.rectangle(self.BOX, fill="#f5f5f5"); d.text((260, 110), f"Hits {self.score}  Missed {self.missed}", fill="#333")
        if self.at: x, y = self.at; d.ellipse((x - 28, y - 28, x + 28, y + 28), fill="#d92b2b"); d.ellipse((x - 14, y - 14, x + 14, y + 14), fill="white"); d.ellipse((x - 6, y - 6, x + 6, y + 6), fill="#d92b2b")
class Flap(Game):  # a bird that falls, and gaps to fly through. Space flaps
    say, want, BOX = "Play this game for me, space flaps the bird. Get through five pipes", 5, (340, 100, 940, 800)
    def setup(self): self.y, self.v, self.go, self.last = 430., 0., False, time.perf_counter(); self.pipes = [[1000 + 270 * k, self.r.randint(280, 600), False] for k in range(4)]
    def hit(self, k):
        if k == "space" and not self.over: self.go, self.v = True, -420.
    def advance(self, now):
        dt = min(.1, now - self.last); self.last = now
        if not self.go or self.over: return
        self.v += 1300 * dt; self.y += self.v * dt
        for p in self.pipes:
            p[0] -= 190 * dt
            if p[0] < 460 and not p[2]: p[2] = True; self.score += 1
            if abs(p[0] - 500) < 30 + 16 and abs(self.y - p[1]) > 95 - 16: self.over = True
        if self.pipes[0][0] < 300: self.pipes.pop(0); self.pipes.append([self.pipes[-1][0] + 270, self.r.randint(280, 600), False])
        if not 110 < self.y < 760: self.over = True
    def draw(self, d, now):
        d.rectangle(self.BOX, fill="#70c5ce")
        for x, y, _ in self.pipes:
            a, b = max(340, x - 30), min(940, x + 30)
            if a < b: d.rectangle((a, 100, b, y - 95), fill="#5fb336", outline="#33521f"); d.rectangle((a, y + 95, b, 770), fill="#5fb336", outline="#33521f")
        d.rectangle((340, 770, 940, 800), fill="#ded895"); d.ellipse((484, self.y - 14, 516, self.y + 14), fill="#f7d51d", outline="#533"); d.rectangle((510, self.y - 2, 522, self.y + 6), fill="#f28c28"); d.text((630, 120), str(self.score), fill="white")
        if self.over: d.text((600, 400), "Game over. Press R", fill="black")
class Runner(Game):  # a black and white runner that jumps over blocks and speeds up. Space or up jumps
    say, want, BOX = "Play this runner game, jump over eight blocks", 8, (300, 300, 980, 620)
    def setup(self): self.h, self.v, self.go, self.speed, self.last = 0., 0., False, 420., time.perf_counter(); self.blocks = [[1000 + 460 * k + self.r.randint(0, 160), self.r.choice((24, 40)), False] for k in range(4)]
    def hit(self, k):
        if k in ("space", "up") and not self.over:
            if not self.go: self.go = True
            elif self.h == 0: self.v = 700.
    def advance(self, now):
        dt = min(.1, now - self.last); self.last = now
        if not self.go or self.over: return
        self.speed += 12 * dt; self.h += self.v * dt; self.v -= 2300 * dt
        if self.h <= 0: self.h, self.v = 0., 0.
        for b in self.blocks:
            b[0] -= self.speed * dt
            if b[0] + b[1] < 360 and not b[2]: b[2] = True; self.score += 1
            if b[0] < 396 and b[0] + b[1] > 364 and self.h < 40: self.over = True
        if self.blocks[0][0] < 250: self.blocks.pop(0); self.blocks.append([self.blocks[-1][0] + 460 + self.r.randint(0, 160), self.r.choice((24, 40)), False])
    def draw(self, d, now):
        d.rectangle(self.BOX, fill="#f7f7f7"); d.line((300, 561, 980, 561), fill="#535353", width=2); d.rectangle((362, 516 - self.h, 398, 560 - self.h), fill="#535353"); d.text((900, 320), f"{self.score:05d}", fill="#535353")
        for x, w, _ in self.blocks:
            a, b = max(300, x), min(980, x + w)
            if a < b: d.rectangle((a, 520, b, 560), fill="#535353")
        if not self.go: d.text((560, 400), "Press space to start", fill="#535353")
        if self.over: d.text((580, 400), "G A M E  O V E R", fill="#535353")
class Green(Game):  # a reaction test: red for a while, then green. Five times
    say, want, BOX = "Do this reaction test five times, click as soon as it turns green", 5, (200, 150, 1080, 750)
    def setup(self): self.state, self.times = "wait", []; self.due = time.perf_counter() + self.r.uniform(1, 2.5)
    def advance(self, now):
        if self.state == "wait" and now >= self.due: self.state, self.since = "go", now
        if self.state == "go" and now - self.since > .4: self.over = True
        if self.state == "shown" and now - self.since > .8: self.state, self.due = "wait", now + self.r.uniform(1, 2.5)
    def tap(self, x, y):
        now = time.perf_counter()
        if self.over or not (200 < x < 1080 and 150 < y < 750): return
        if self.state == "go": self.times.append(now - self.since); self.score += 1; self.state, self.since = "shown", now
        elif self.state == "wait": self.over = True
    def draw(self, d, now): d.rectangle(self.BOX, fill={"wait": "#ce2636", "go": "#4bdb6a", "shown": "#2b87d1"}[self.state]); d.text((560, 430), "Too soon or too slow" if self.over else {"wait": "Wait for green", "go": "Click!", "shown": f"{self.times[-1] * 1000 if self.times else 0:.0f} ms"}[self.state], fill="white")
class Dodge(Game):  # rocks fall in five lanes, a car at the bottom moves one lane for each press of an arrow
    say, want, BOX = "Play this car game, get past ten rocks", 10, (440, 100, 840, 800)
    def setup(self): self.lane, self.rocks, self.last, self.due = 2, [], time.perf_counter(), time.perf_counter() + 1
    def hit(self, k): self.lane = max(0, min(4, self.lane + {"left": -1, "a": -1, "right": 1, "d": 1}.get(k, 0)))
    def advance(self, now):
        dt = min(.1, now - self.last); self.last = now
        if self.over: return
        if now > self.due: self.rocks.append([self.lane if self.r.random() < .6 else self.r.randint(0, 4), 80.]); self.due = now + .55
        for k in self.rocks: k[1] += 430 * dt; self.over |= k[0] == self.lane and 690 < k[1] + 24 and k[1] - 24 < 770
        self.score += sum(k[1] > 800 for k in self.rocks); self.rocks = [k for k in self.rocks if k[1] <= 800]
    def draw(self, d, now):
        d.rectangle(self.BOX, fill="#2d2d35")
        for i in range(1, 5): d.line((440 + 80 * i, 100, 440 + 80 * i, 800), fill="#666")
        for l, y in self.rocks: d.ellipse((456 + 80 * l, y - 24, 504 + 80 * l, y + 24), fill="#c77b3b")
        d.rectangle((460 + 80 * self.lane, 695, 500 + 80 * self.lane, 765), fill="#e23b3b"); d.text((450, 110), f"Score {self.score}", fill="white"); self.over and d.text((600, 400), "CRASHED", fill="white")
class Retro(Snake):  # another look, another board, and it already moves
    say, want = "Get to six in this snake game", 6
    def setup(self): super().setup(); self.dir = (1, 0); self.stepped = time.perf_counter(); self.apple = (14, 3)
    def draw(self, d, now):
        x0, y0 = self.BOX[:2]; d.rectangle((394, 194, 1000, 730), outline="#888", width=4); d.text((400, 170), f"SCORE {self.score}", fill="white")
        for c, r in self.body: d.rectangle((x0 + c * 35 + 1, y0 + r * 35 + 1, x0 + c * 35 + 33, y0 + r * 35 + 33), fill="#2ecc40")
        c, r = self.apple; d.rectangle((x0 + c * 35 + 4, y0 + r * 35 + 4, x0 + c * 35 + 30, y0 + r * 35 + 30), fill="#ff4136"); self.over and d.text((650, 450), "GAME OVER", fill="white")
class Pong(Game):  # held back until everything else was finished: a paddle at the right, w and s, the ball gets faster
    say, want, BOX = "Play pong for me, I am the right paddle, W is up and S is down. Hit the ball five times", 5, (240, 150, 1040, 750)
    def setup(self): self.y, self.b, self.v, self.last = 450., [500., 400.], [430., self.r.choice((-260, 260))], time.perf_counter()
    def advance(self, now):
        dt = min(.1, now - self.last); self.last = now
        if self.over: return
        self.y = min(700, max(200, self.y + (("s" in self.down) - ("w" in self.down)) * 620 * dt))
        for i in (0, 1): self.b[i] += self.v[i] * dt
        if not 162 < self.b[1] < 738: self.v[1] = -self.v[1]; self.b[1] = min(738, max(162, self.b[1]))
        if self.b[0] < 272: self.v[0] = abs(self.v[0]); self.b[0] = 272
        if self.v[0] > 0 and self.b[0] > 988:
            if abs(self.b[1] - self.y) < 62: self.score += 1; self.v = [-self.v[0] * 1.06, self.r.uniform(-420, 420)]
            else: self.over = True
    def draw(self, d, now): d.rectangle(self.BOX, fill="black"); d.line((640, 150, 640, 750), fill="#444", width=3); d.rectangle((246, self.b[1] - 50, 260, self.b[1] + 50), fill="white"); d.rectangle((1000, self.y - 50, 1014, self.y + 50), fill="white"); x, y = self.b; d.rectangle((x - 11, y - 11, x + 11, y + 11), fill="white"); d.text((660, 160), f"{self.score}", fill="white"); self.over and d.text((600, 430), "YOU LOSE", fill="white")
class Tiles(Game):  # held back as well: black tiles slide down four columns, each has to be clicked before it leaves
    say, want, BOX = "Play this piano tiles game, click the black tiles before they get to the bottom, get twenty", 20, (440, 100, 840, 800)
    def setup(self): self.tiles, self.last, self.speed = [[self.r.randint(0, 3), 100. - 175 * k, False] for k in range(5)], time.perf_counter(), 330.
    def advance(self, now):
        dt = min(.1, now - self.last); self.last = now
        if self.over: return
        self.speed += 4 * dt
        for k in self.tiles: k[1] += self.speed * dt; self.over |= k[1] > 800 and not k[2]
        self.tiles = [k for k in self.tiles if k[1] <= 800]
        while len(self.tiles) < 6: self.tiles.append([self.r.randint(0, 3), min(k[1] for k in self.tiles) - 175, False])
    def tap(self, x, y):
        if self.over or not (440 <= x < 840 and 100 <= y < 800): return
        hit = next((k for k in self.tiles if k[0] == int((x - 440) // 100) and k[1] <= y < k[1] + 175), None)
        if hit and not hit[2]: hit[2] = True; self.score += 1
        elif not hit: self.over = True
    def draw(self, d, now):
        d.rectangle(self.BOX, fill="white")
        for c, y, hit in self.tiles:
            a, b = max(100, y), min(800, y + 174)
            if a < b: d.rectangle((440 + 100 * c, a, 539 + 100 * c, b), fill="#c9c9c9" if hit else "#111")
        for i in range(5): d.line((440 + 100 * i, 100, 440 + 100 * i, 800), fill="#999")
        d.text((640, 80), str(self.score), fill="#e33"); self.over and d.text((610, 430), "GAME OVER", fill="#e33")
GAMES = dict(snake=Snake, catch=Catch, targets=Targets, flap=Flap, runner=Runner, green=Green, dodge=Dodge, retro=Retro, pong=Pong, tiles=Tiles)
OWN = dict(snake="def step(s):\n    if snake(400,200,995,725,17,15,'blue','red') >= 5: return 'Reached 5'",
           catch="def step(s):\n    b = find('yellow',300,140,980,800)\n    p = find('blue',300,740,980,800)\n    if not b or not p: return None\n    d = b[0][0]-p[0][0]\n    if d > 20: release('left'); hold('right')\n    elif d < -20: release('right'); hold('left')\n    else: release('left'); release('right')",
           targets="def step(s):\n    t = find('red',240,140,1040,800,200)\n    if t and secs() > s.get('next',0): click(t[0][0],t[0][1]); s['n'] = s.get('n',0)+1; s['next'] = secs()+0.1\n    if s.get('n',0) >= 11: return 'Clicked'",
           retro="def step(s):\n    if snake(397,196,999,729,18,16,'green','red') >= 6: return 'Reached 6'",
           dodge="def step(s):\n    d = lanes('orange',440,100,840,770,5)\n    p = find('red',440,690,840,770)\n    if not p or secs() < s.get('t',0): return None\n    i = int((p[0][0]-440)//80)\n    if d[i] < 250:\n        best = max([j for j in (i-1,i,i+1) if 0 <= j < 5], key=lambda j: d[j])\n        if best != i: press('right' if best > i else 'left'); s['t'] = secs() + 0.1",
           flap="def step(s):\n    b = find('yellow',480,100,530,765,200)\n    if not b: return None\n    y = b[0][1]\n    p = [q for q in find('green',455,100,940,765,200) if q[1] + q[3]/2 > 740]\n    gap = min(p, key=lambda q: q[0]) if p else None\n    want = gap[1] - gap[3]/2 - 60 if gap else 430\n    if y > want and secs() > s.get('t',0): press('space'); s['t'] = secs() + 0.12",
           runner="def step(s):\n    if secs() < 0.1: press('space'); return None\n    near = share(400,530,480,556,'gray')\n    if near > 0.05 and secs() > s.get('t',0): press('space'); s['t'] = secs() + 0.4")
def jpeg(im): buf = io.BytesIO(); im.save(buf, "JPEG", quality=72); return base64.b64encode(buf.getvalue()).decode()
def play(game, code, box, secs, me=None):
    r = reflex.Reflex(game.grab, game, lambda x, y: (float(x), float(y))); told = r.run(code, [int(v) for v in box], secs, (0, 0, W, H), me); game.film = r.strip(); return told, r.rate
if __name__ == "__main__":
    which = sys.argv[1]
    if which == "agent":  # the real agent from the spoken words to the answer; only the window, the keys and the mouse are made up
        import threading, types, agent, screen
        G = GAMES[sys.argv[3]]; box = {"g": G(3)}; t0 = time.time(); steps = []
        class FakeBody:
            def __init__(self, hands, hwnd): self.h = hands; box["g"] = G(5) if box["g"].over else box["g"]
            def key(self, k, down): box["g"].key(k, down)
            def click(self, x, y): box["g"].click(x, y)
            def move(self, x, y): pass
            def check(self): self.h.check()
            def front(self): return True
        class Hands:
            stop, held_until = threading.Event(), 0
            def check(self):
                if self.stop.is_set(): raise agent.Stopped()
            def begin(self): self.stop.clear()
            def windows(self): return [(1, "Game")]
            def pause(self, s): time.sleep(s)
            def click(self, x, y, *a): box["g"].click(x, y)
            def keys(self, k): box["g"].key(k.lower(), True); box["g"].key(k.lower(), False)
        class Eyes:
            def look(self, **k): im = Image.fromarray(box["g"].picture()); v = screen.View("", im.size, (0, 0), 1.0, "Game", 1, [], im); return v
            def settle(self, check): time.sleep(.1)
            def name_at(self, x, y): return ""
            def wait_ready(self, check, s): time.sleep(s)
        agent.win32gui = types.SimpleNamespace(GetForegroundWindow=lambda: 1, GetWindowText=lambda h: "Game", GetWindowRect=lambda h: (0, 0, W, H))
        agent.Body, agent.is_elevated, agent.process_name, agent.screen_of, agent.describe_screens, agent.grab = FakeBody, lambda h: False, lambda h: "game", lambda h: 1, lambda: "", lambda b: Image.fromarray(box["g"].grab(b))
        a = agent.Agent(on_step=lambda text, kind: steps.append((round(time.time() - t0, 1), text)), model=sys.argv[2]); a.hands, a.eyes = Hands(), Eyes()
        for b in (a.brain, a.spare): b and b.warm.wait(30)
        time.sleep(3); box["g"] = G(3); t0 = time.time(); said = a.run(G.say)
        print(f"{'PASS' if box['g'].score >= G.want else 'FAIL'} agent {sys.argv[2]} {sys.argv[3]}: score {box['g'].score} of {G.want} in {time.time() - t0:.1f} s, by {a.who}\n   {steps}\n   said {said!r}", flush=True)
        t0 = time.time(); steps.clear(); box["g"] = G(8); said = a.run("nice, play it again"); print(f"   again: score {box['g'].score} in {time.time() - t0:.1f} s {steps} said {said!r}")
    elif which == "own":
        for name, G in GAMES.items():
            if name not in OWN or len(sys.argv) > 3 and name not in sys.argv[3].split(","): continue
            won, rates = 0, []; n = int(sys.argv[2]) if len(sys.argv) > 2 else 2
            for k in range(n):
                g = G(k); told, rate = play(g, OWN[name], G.BOX, 20); won += g.score >= G.want; rates.append(rate)
                if g.score < G.want: print("  ", name, "score", g.score, told[:300])
            print(f"{'PASS' if won == n else 'FAIL'} {name}: {won} of {n} won, {min(rates):.0f} looks a second", flush=True)
    else:
        import agent, cloud
        for name, G in GAMES.items():
            if len(sys.argv) > 2 and sys.argv[2] != name: continue
            b = agent.Haiku() if which == "haiku" else cloud.Cloud(agent.SYSTEM, which); b.warm.wait(30); g = G(3); film, note, t0 = None, f"Command: {G.say}\nActive window: 'Game'\nOpen windows: ['Game']\nControls:\n(none readable, use the screenshot)", time.time(); tries, trace = 0, []
            for turn in range(6):
                shot = Image.fromarray(g.picture()); t = time.time(); acts = []
                for a in agent.lines_to_actions(b.ask(note, [jpeg(shot), jpeg(film)] if film else jpeg(shot), lambda: None)):
                    acts.append(a)
                    if a["a"] in ("reflex", "done", "look"): break
                    if a["a"] == "click" and a.get("x") is not None: g.click(a["x"], a["y"])
                wrote = time.time() - t; r = next((a for a in acts if a["a"] == "reflex"), None); trace.append((round(wrote, 1), [a["a"] for a in acts]))
                if not r: break
                if not r.get("code"): g = G(3); note = f"{reflex.MANUAL}\n\nMeasured in the picture now, color [x0,y0,x1,y1]: {reflex.things(g.picture())}"; continue
                tries += 1; os.environ.get("CODE") and print(f"--- {which} {name} try {tries} box {r.get(chr(98)+chr(111)+chr(120))} me {r.get(chr(109)+chr(101))}\n{r[chr(99)+chr(111)+chr(100)+chr(101)]}", flush=True)
                try: film, g = None, G(3 + tries); told, _ = play(g, r["code"], r.get("box") or (0, 0, W, H), min(25, r.get("secs", 25)), r.get("me")); film = g.film
                except reflex.Refused as e: told = f"Not run: {e}"
                trace.append((told[:260], "score", g.score))
                if g.score >= G.want or tries == 3: break
                note = f"The reflex ran. {told}{' The second picture shows its last moments, to find out what went wrong.' if film else ''}\nThe game is ready to start again. Write a better reflex.\nActive window: 'Game'\nControls:\n(none readable, use the screenshot)"
            print(f"{'PASS' if g.score >= G.want else 'FAIL'} {which} {name}: score {g.score} of {G.want}, {tries} tries, {time.time() - t0:.1f} s", *trace, sep="\n    ", flush=True); b.close()
    sys.stdout.flush(); os._exit(0)
