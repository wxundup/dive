"""Recorded speech in, real Haiku, real mouse and keyboard, in a practice window. Will not start while someone is using the PC."""
import ctypes, json, os, subprocess, sys, tempfile, threading, time, wave
from ctypes import wintypes as w
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(HERE))
ctypes.windll.shcore.SetProcessDpiAwareness(2)
import numpy as np, win32api, win32con, win32gui
from core import Core
class L(ctypes.Structure): _fields_ = [("c", w.UINT), ("t", w.DWORD)]
def idle():
    l = L(8, 0); ctypes.windll.user32.GetLastInputInfo(ctypes.byref(l)); return (ctypes.windll.kernel32.GetTickCount() - l.t) / 1000
end = time.time() + 50
while idle() < 30 and time.time() < end: time.sleep(1)
if idle() < 30: sys.exit(f"PC in use (idle {idle():.0f}s), not starting")
# A Dive already running (the tray app) hears the same microphone and drives the same desktop: refuse rather than mix the two.
if ctypes.windll.kernel32.OpenMutexW(0x00100000, False, "DiveVoiceControl"): sys.exit("Another Dive is running (tray app). Quit it, then run this test.")
folder = tempfile.mkdtemp(prefix="dive_test_"); path = os.path.join(folder, "window.json")
before, cursor, events, ok = win32gui.GetForegroundWindow(), win32api.GetCursorPos(), [], True
core = Core(lambda m: events.append((time.time(), m)), folder=folder)
core.ears.listen(False); core.ears.listen = lambda on: None  # recordings only, the real microphone stays closed
p = subprocess.Popen([sys.executable, os.path.join(HERE, "window.py"), path])
state = lambda: json.load(open(path))
def say(name, tail=1.3):
    f = wave.open(os.path.join(HERE, "..", "bench", f"say-{name}.wav")); a = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768
    loud = np.nonzero(abs(a) > .01)[0]; a = a[: loud[-1] + 800]; finished = time.time() + len(a) / 16000
    a = np.concatenate([a, np.zeros(int(16000 * tail), np.float32)])
    for i in range(0, len(a) - 512, 512):
        core.ears._audio.append(a[i:i + 512]); core.ears._wake.set(); time.sleep(512 / 16000)
        if time.time() > finished + 1.4 and core.running: break
    return finished
heard = []; _h = core.ears.on_heard
def on_heard(t, f): heard.append(t); _h(t, f)
core.ears.on_heard = on_heard
def rest(limit=20):
    end = time.time() + limit
    while core.running and time.time() < end: time.sleep(.02)
    time.sleep(.2)
def fence():
    """Real input may only ever reach the practice window."""
    H = type(core.agent.hands); send, focus = H._send, H.focus
    def only(self, items):
        import win32process
        f = win32gui.GetForegroundWindow()
        if not f or win32process.GetWindowThreadProcessId(f)[1] not in mine: self.stop.set(); raise RuntimeError("test fence: another window is in front")
        send(self, items)
    def blocked(*a): raise RuntimeError("not available in this test")
    import win32process; mine = {win32process.GetWindowThreadProcessId(hwnd)[1]}
    H._send, H.open_app, H.open_url = only, blocked, blocked
    H.focus = lambda self, h: focus(self, h) if h == hwnd or not core.running else blocked()
def front():
    core.agent.hands.begin(); win32gui.ShowWindow(hwnd, win32con.SW_MAXIMIZE); core.agent.hands.focus(hwnd); time.sleep(.3)
def check(name, good, extra=""):
    global ok; ok &= bool(good); print("PASS" if good else "FAIL", name, extra, flush=True)
def steps(): return [(s["t"], s["text"]) for s in (core.steps if core.running or not core.history else core.history[0]["steps"])]
try:
    core.agent.spare.warm.wait(20); time.sleep(1.5); hwnd = win32gui.FindWindow(None, "Dive practice"); assert hwnd; fence(); front()
    say("chat"); check("talk that is not for Dive is ignored, no model call", not core.running and not core.history and core.agent.brain is None)
    done = say("fill"); rest(); s = state(); first = next((t for t, m in events if t > done and m["type"] == "step"), done)
    check("hands-free command", "Anna" in s["name"] and s["news"], f"{first - done:.2f} s from last word to first action, {steps()}")
    front(); n = len(events); done = say("list"); rest(); s = state(); early = [m["step"]["text"] for t, m in events[n:] if m["type"] == "step" and t < done]
    check("a spoken list is worked on while it is being said", s["name"] and s["city"] == "Lisbon" and s["size"] == "Large" and not s["clicks"] and len(early) >= 2, f"{len(early)} before the last word: {early} {s}")
    front(); a = threading.Thread(target=say, args=("long",)); a.start()
    while not (core.running and core.steps): time.sleep(.01)
    a.join(); check("still running when interrupted", core.running, str(steps())) if core.running else print("note: finished before the interruption", steps())
    done = say("fix"); rest(); s = state(); check("spoken correction changes the task", s["city"] == "Oslo", f"{steps()} {core.history[0]['result']} window={s}")
    front(); core.submit("Set the size to large, then write Rome in the city field, then wait two seconds, then turn the newsletter off")
    while not core.steps: time.sleep(.01)
    say("stop", .8); rest(); check("saying stop ends it", core.history[0]["status"] == "stopped", str(steps()))
    say("after"); rest(); s = state(); check("a correction after stopping is understood", s["size"] == "Medium", f"{steps()} {core.history[0]['result']}")
    front(); done = say("del", 4)
    end = time.time() + 6
    while not core.asking and time.time() < end: time.sleep(.02)
    asked = core.asking; text = core.state["text"]; say("no", 1); rest(); check("asks first, and a spoken no cancels", asked and "Delete account" not in state()["clicks"], text)
finally:
    p.kill(); core.close(); win32api.SetCursorPos(cursor)
    try: core.agent.hands.begin(); core.agent.hands.focus(before)
    except Exception: pass
print("heard:", heard, "limits seen:", bool(core.limits)); sys.stdout.flush(); os._exit(not ok)
