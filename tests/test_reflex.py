"""What a reflex may and may not do. Nothing here touches the screen or the keyboard."""
import os, sys, time, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import numpy as np
import reflex

class Body:
    def __init__(self): self.did, self.there = [], True
    def key(self, k, down): self.did.append((k, down))
    def click(self, x, y): self.did.append(("click", x, y))
    def move(self, x, y): pass
    def check(self): pass
    def front(self): return self.there

def picture(box): p = np.full((100, 200, 3), 255, np.uint8); p[40:60, 100:120] = (230, 30, 30); return p
def run(code, secs=.3, avoid=(), grab=picture, body=None):
    b = body or Body(); r = reflex.Reflex(grab, b, lambda x, y: (float(x), float(y)), avoid); return r.run(code, (0, 0, 200, 100), secs, (0, 0, 200, 100)), b.did

class Test(unittest.TestCase):
    def test_refuses(self):
        for bad in ("import os\ndef step(s): pass", "def step(s): open('x')", "def step(s): s.__class__", "def step(s): ().__class__.__mro__", "def step(s): getattr(s,'x')", "def step(s): '{0.x}'.format(s)", "class A: pass\ndef step(s): pass",
                    "def step(s):\n    with s: pass", "x = 1", "def step(s:", "@print\ndef step(s): pass", "def step(s): __import__('os')", "async def step(s): pass", "def step(s): eval('1')", "def step(s): f'{s.x}'", "def step(s): raise ValueError"):
            try: told, did = run(bad); self.assertRegex(told, "NameError|reflex", bad); self.assertEqual(did, [])
            except reflex.Refused: pass
    def test_ends(self):
        for endless in ("def step(s):\n    while True: pass", "def step(s):\n    for i in range(10**12): pass", "def step(s):\n    try:\n        while True: pass\n    except: pass\n    while True: pass", "def step(s): return [0 for a in range(200000) for b in range(200000)]", "def f(n): return n and (f(n-1) or f(n-1))\ndef step(s): f(400)",
                        "def step(s):\n    f = lambda n: n and (f(n-1) or f(n-1))\n    f(400)", "while True: pass\ndef step(s): pass"):
            t = time.time()
            try: run(endless)
            except reflex.Refused: pass
            self.assertLess(time.time() - t, 3, endless)
    def test_big_numbers(self):
        for big in ("def step(s): return str(9**9**9)", "def step(s):\n    x = [0]\n    for i in range(60): x = x * 2\n    return 'x'", "def step(s): 'a' * 10**11", "def step(s): 1 << 10**11", "def step(s):\n    x = [0]\n    for i in range(60): x += x", "def step(s):\n    x = 9\n    for i in range(60): x *= x", "def step(s): return '%999999999d' % 1", "def step(s): return f'{1:999999999}'"):
            t = time.time()
            try: run(big)
            except (reflex.Refused, MemoryError): pass
            self.assertLess(time.time() - t, 3, big)
    def test_keys(self):
        for key in ("enter", "win", "ctrl", "alt+f4", "delete", "f5", "tab", "esc"):
            with self.assertRaises(reflex.Refused): run(f"def step(s): press({key!r})")
        _, did = run("def step(s):\n    if not s: s['x'] = 1; hold('left')"); self.assertEqual(did, [("left", True), ("left", False)])  # it always lets go
        _, did = run("def step(s):\n    if s.get('n'): boom()\n    s['n'] = 1; hold('a')"); self.assertEqual(did, [("a", True), ("a", False)])
    def test_mouse(self):
        _, did = run("def step(s):\n    x = find('red')[0]; click(x[0],x[1]); return 'ok'"); self.assertAlmostEqual(did[0][1], 110, delta=2); self.assertAlmostEqual(did[0][2], 50, delta=2)
        with self.assertRaises(reflex.Refused): run("def step(s): click(110,50)", avoid=[(90, 30, 130, 70)])
        with self.assertRaises(reflex.Refused): run("def step(s): click(900,50)")
    def test_other_window(self):
        b = Body(); b.there = False; told, did = run("def step(s): press('a')", body=b); self.assertIn("another window", told); self.assertEqual(did, [])
    def test_colors(self):
        got = [reflex.NAMES[int(reflex.names(np.array(c, np.uint8)))] for c in ((0, 0, 0), (255, 255, 255), (83, 83, 83), (231, 71, 29), (74, 116, 233), (170, 215, 81), (255, 220, 40), (150, 60, 200), (40, 200, 220))]
        self.assertEqual(got, ["black", "white", "gray", "red", "blue", "green", "yellow", "purple", "cyan"])
    def test_counts(self): self.assertIn("finished: 7", run("def step(s):\n    s['n'] = s.get('n', 5)\n    s['n'] += 1\n    a = [1, 2]; a[0] += 3; b = sum(x*2 for x in a) % 100\n    return str(s['n'] + 1) + ' ' + str(b)")[0])
    def test_never(self): self.assertIn("never found any", run("def step(s): find('green')")[0])
if __name__ == "__main__": unittest.main(verbosity=0)
