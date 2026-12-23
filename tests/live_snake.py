"""The real Google Snake in a hidden window. live_snake.py [goal] [-v]   Plays with the helper in reflex.py, or with a reflex a model writes (haiku)."""
import sys, threading, queue
from web import *
from PIL import Image
import reflex
goal, talk = int(next((a for a in sys.argv[1:] if a.isdigit()), 10)), "-v" in sys.argv

class Live:
    """What a reflex needs, with the page in the main thread and the reflex in another."""
    def __init__(self, page): self.p, self.todo, self.now, self.n = page, queue.Queue(), page.picture(), 0; self.t = QTimer(interval=8, timeout=self.tick); self.t.start()
    def tick(self):
        while not self.todo.empty(): f, a = self.todo.get(); f(*a)
        self.now = self.p.picture(); self.n += 1
    def grab(self, b): return self.now[b[1]:b[3], b[0]:b[2]]
    def key(self, k, down): self.todo.put((self.p.key, (k, down)))
    def click(self, x, y): self.todo.put((self.p.click, (x, y)))
    def move(self, x, y): pass
    def check(self): pass
    def front(self): return True

def start():
    p = Page("https://www.google.com/fbx?fbx=snake_arcade"); spin(6000); p.click(612, 580); spin(1500); return p
if __name__ == "__main__":
    p = start(); live = Live(p); spin(300); Image.fromarray(live.now).save("bench/shots/live-snake.png"); print(reflex.things(live.now))
    if talk:
        o = reflex.Reflex.snake; last = [None]
        def snake(self, *a):
            n = o(self, *a); k = list(self.snakes.values())[0]; st = (k["trail"][-1:], k["dir"], k["food"], k["late"], n)
            if st != last[0]: last[0] = st; print(round(self.at % 100, 2), *self.boards.values(), *st, k["trail"], sorted(k["on"] - set(k["trail"])), k["plan"], flush=True)
            return n
        reflex.Reflex.snake = snake
    out = []; r = reflex.Reflex(live.grab, live, lambda x, y: (float(x), float(y)))
    code = f"def step(s):\n    if snake(343,224,938,749,17,15,'blue','red') >= {goal}: return 'Reached {goal}'"
    def go():
        try: out.append(r.run(code, (343, 224, 938, 749), 90, (0, 0, p.w, p.h)))
        except Exception as e: out.append(repr(e))
    th = threading.Thread(target=go); t0 = time.time(); th.start(); frames = []
    while th.is_alive(): spin(30); time.time() - t0 < 6 and len(frames) < 40 and frames.append(live.now[220:752, 340:940][::3, ::3])
    print(out[0], f"{live.n / (time.time() - t0):.0f} pictures a second"); Image.fromarray(live.now).save("bench/shots/live-end.png")
    if talk: Image.fromarray(np.vstack([np.hstack(frames[i:i + 8]) for i in range(0, len(frames) // 8 * 8, 8)])).save("bench/shots/live-frames.png")
    sys.stdout.flush(); os._exit(0)
