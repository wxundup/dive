"""A stream on screen 1, a drawing board on screen 2, in front. Made-up pictures, real model, nothing on the desktop is touched.
python two_screens.py haiku|glm|luna|... [times]"""
import json, os, re, sys, time
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(HERE)); D = HERE + "/eyes_data/"
from PIL import Image
import agent
from hands import Hands
from screen import View
P = {1: Image.open(D + "call.png").convert("RGB"), 2: Image.open(D + "draw.png").convert("RGB")}
P[2].paste((255, 255, 255), (300, 300, 1300, 900))  # an empty board
done, front = [], [1]
class H(Hands):
    def _load_apps(self): pass
    def begin(self): self.stop.clear()
    def check(self):
        if self.stop.is_set(): raise agent.Stopped()
    def _send(self, i): raise AssertionError("real input")
    def click(self, x, y, button="left", count=1, hold=None): done.append(("click", round(x), round(y)))
    def keys(self, k): done.append(("key", k))
    def type(self, t): done.append(("type", t))
    def scroll(self, *a): pass
    def drag(self, points, button="left", hold=None): done.append(("drag",) + tuple(round(v) for p in points for v in p))
    def glide(self, *a): pass
    def press(self, k, times=1, ms=0): done.append(("key", k))
    def windows(self): return [(1, "Boardly - Chrome"), (2, "Build Club - Discord")]
    def focus(self, h): (done.append(("focus", h)), front.__setitem__(0, h))
    def find_window(self, t): return next((h for h, n in self.windows() if t.lower()[:8] in n.lower()), None)
    def to_screen(self, *a): done.append(("move",))
class E:
    def look(self, wait=0, screen=None, windows=()):
        s = int(screen or 3 - front[0]); return View("", (2000, 1125), (0, 0) if s == 1 else (-2000, 0), 1, "Build Club - Discord" if s == 1 else "Boardly - Chrome", front[0], [], P[s], time.time(), s)
    def settle(self, check, longest=0): check()
    def wait_ready(self, check, longest): check()
    def name_at(self, x, y): return ""
agent.Hands, agent.Eyes, agent.is_elevated, agent.process_name = H, E, lambda h: False, lambda h: ""
agent.screens = lambda: [(0, 0, 2000, 1125), (-2000, 0, 0, 1125)]; agent.screen_of = lambda h: 1 if h == 2 else 2
agent.describe_screens = lambda: "Screens: 1 (main, 2000x1125), 2 (left of main, 2000x1125)"
agent.win32gui = type("G", (), {"GetForegroundWindow": staticmethod(lambda: front[0]), "GetWindowText": staticmethod(lambda h: ""), "GetWindowRect": staticmethod(lambda h: (-2000, 0, 0, 1125))})
if __name__ == "__main__":
    ok = 0; n = int((sys.argv + ["1"])[2]) if len(sys.argv) > 2 else 1; cases = [("I want you to put in text what's popping in the center and then put it above", r"ship weather apps"), ("Write the headline from the Discord stream on the board", r"ship weather apps"), ("What does the green button on the stream say?", None), ("Pick the eraser", "eraser")]
    a = agent.Agent(); a.model = sys.argv[1]; a.spare.warm.wait(20)
    for c, want in cases * n:
        done.clear(); front[0] = 1; a._drop(); a.small = None; a.recent = []; a.aside = []; t = time.time()
        try: r = a.run(c)
        except Exception as e: r = repr(e)
        typed = " ".join(x[1] for x in done if x[0] == "type").lower()
        good = "2,481" in r if want is None else any(x[0] == "click" and 1154 <= x[1] + 2000 <= 1194 and 96 <= x[2] <= 136 for x in done) if want == "eraser" else bool(re.search(want, typed)) and any(x[0] == "click" and x[1] < 0 for x in done)
        ok += good; print("PASS" if good else "FAIL", f"{time.time() - t:.1f}s", c, "|", done, "->", r[:200], "+".join(a.who), flush=True)
    print(f"{sys.argv[1]}: {ok}/{len(cases) * n}"); a.close(); os._exit(0)
