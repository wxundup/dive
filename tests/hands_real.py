"""The real mouse on a practice window: drag and drop, picking several, drawing, setting a slider.
"set" only: no mouse, the window never takes the keyboard. Everything else waits until nobody has used the PC for 30 s, up to the given minutes."""
import ctypes, json, os, subprocess, sys, tempfile, time
from ctypes import wintypes as w
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(HERE)); ctypes.windll.shcore.SetProcessDpiAwareness(2)
import win32api, win32gui
from hands import Hands
from screen import Eyes
class L(ctypes.Structure): _fields_ = [("c", w.UINT), ("t", w.DWORD)]
def idle(): l = L(8, 0); ctypes.windll.user32.GetLastInputInfo(ctypes.byref(l)); return (ctypes.windll.kernel32.GetTickCount() - l.t) / 1000
quiet = sys.argv[1] == "set"; f = os.path.join(tempfile.mkdtemp(), "s.json"); ok = True
if not quiet:
    end = time.time() + 60 * float(sys.argv[1])
    while idle() < 30:
        if time.time() > end: sys.exit("NOT RUN: the PC was in use the whole time")
        time.sleep(2)
def check(n, good, x=""): global ok; ok &= bool(good); print("PASS" if good else "FAIL", n, x, flush=True)
def state():
    time.sleep(.35)
    for _ in range(20):
        try: return json.load(open(f))
        except ValueError: time.sleep(.05)  # caught it half written
    raise SystemExit("the practice window wrote nothing readable")
before, cursor = win32gui.GetForegroundWindow(), win32api.GetCursorPos(); p = subprocess.Popen([sys.executable, os.path.join(HERE, "practice.py"), f] + (["quiet"] if quiet else []))
try:
    e, h = Eyes(), Hands(); hwnd = 0; end = time.time() + 15
    while not hwnd and time.time() < end: hwnd = win32gui.FindWindow(None, "Dive practice"); time.sleep(.1)
    time.sleep(.8); import queue; r = queue.Queue(); box = win32gui.GetWindowRect(hwnd); e._jobs.put((hwnd, box, r)); els = r.get(timeout=5); mid = lambda n: next(((x[2] + x[4]) / 2, (x[3] + x[5]) / 2) for x in els if x[1] == n)
    if quiet:
        for v, want in ((20, 20), ("50%", 100), (199, 199)): e.set_value(*mid("bigrye volume"), v); check(f"slider to {v}", state()["slider"] == want, state()["slider"])
        try: e.set_value(*mid("bigrye volume"), 500); check("too high is refused", False)
        except RuntimeError as x: check("too high is refused", "0 to 200" in str(x), x)
        try: e.set_value(*mid("Alpha"), 5); check("a list item takes no value", False)
        except RuntimeError as x: check("a list item takes no value", True, x)
    else:
        h.focus(hwnd); h.begin()
        if win32gui.GetForegroundWindow() != hwnd: sys.exit("NOT RUN: the practice window did not come to the front")
        to = next(x for x in els if x[1] == "To") if any(x[1] == "To" for x in els) else None
        target = ((to[2] + to[4]) / 2, (to[3] + to[5]) / 2) if to else (box[0] + (box[2] - box[0]) * .75, mid("Beta")[1])
        h.drag([mid("Beta"), target]); s = state(); check("drag and drop", s["b"] == ["Beta"] and "Beta" not in s["a"], (s["a"], s["b"]))
        r = queue.Queue(); e._jobs.put((hwnd, box, r)); els = r.get(timeout=5)
        h.click(*mid("Alpha")); h.click(*mid("Delta"), hold="ctrl"); s = state(); check("pick several with ctrl", sorted(s["sel"]) == ["Alpha", "Delta"], s["sel"]); check("ctrl is up again", not win32api.GetAsyncKeyState(0x11) & 0x8000)
        x0, y0, x1, y1 = box; pts = [(x0 + (x1 - x0) * a, y0 + (y1 - y0) * b) for a, b in ((.2, .75), (.5, .9), (.8, .75), (.5, .68))]
        h.drag(pts); s = state(); q = s["pts"]; check("one stroke through every point", len(q) > 20 and all(min(abs(a[0] - (b[0] - pts[0][0]) / s["dpr"] - q[0][0]) + abs(a[1] - (b[1] - pts[0][1]) / s["dpr"] - q[0][1]) for a in q) < 6 for b in pts), f"{len(q)} moves")
finally:
    p.kill()
    if not quiet: win32api.SetCursorPos(cursor); before and win32gui.IsWindow(before) and Hands().focus(before)
sys.stdout.flush(); os._exit(not ok)
