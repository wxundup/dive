"""More than one screen: a window of its own is moved across without taking the focus, and real Haiku is asked to use both screens."""
import os, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import screen, win32api, win32gui, agent
from hands import Hands
from PySide6.QtCore import QEventLoop, QTimer, Qt
from PySide6.QtWidgets import QApplication, QWidget
from plan_live import view
ok = True
def check(name, good, extra=""): global ok; ok &= bool(good); print("PASS" if good else "FAIL", name, extra, flush=True)
if len(screen.screens()) < 2: print("SKIP: one screen"); sys.exit()
def ask(case):
    c, windows, good = case
    b = agent.Haiku(); b.warm.wait(30); titles = [f"{t} [screen {n}]" for t, n in windows]
    note = f"Command: {c}\nScreens: 1 (main, 2560x1440), 2 (left of main, 1920x1080). You see screen 1.\nActive window: 'Mail'\nOpen windows: {titles}\nControls:\n{view.listing()}"
    acts = list(agent.lines_to_actions(b.ask(note, agent.wants_picture(c, view) and view.jpeg, lambda: None))); b.close()
    check(c, good(acts), acts)
W = [("Mail", 1), ("Legcord - Discord", 2), ("Reddit - Google Chrome", 2)]
cases = [("Put Discord on my main monitor", W, lambda a: any(x["a"] == "move" and x["screen"] == 1 and "cord" in x["title"].lower() for x in a)),
         ("What's on my other monitor?", W, lambda a: any(x["a"] == "look" and x.get("screen") == 2 for x in a)),
         ("Switch to Leg Cord", W, lambda a: any(x["a"] in ("focus", "open") and "legcord" in str(x.get("title") or x.get("app")).lower() for x in a))]
ts = [threading.Thread(target=ask, args=(c,)) for c in cases]; [t.start() for t in ts]
qt = QApplication([]); w = QWidget(None, Qt.WindowDoesNotAcceptFocus); w.setAttribute(Qt.WA_ShowWithoutActivating); w.setWindowTitle("Dive screen test"); w.resize(500, 300); w.show(); w.lower()
def spin(ms): l = QEventLoop(); QTimer.singleShot(ms, l.quit); l.exec()
spin(400); h = Hands(); h.focus = lambda hwnd: None; hw = int(w.winId()); front = win32gui.GetForegroundWindow()
for n in (2, 1):
    box = win32api.GetMonitorInfo(win32api.MonitorFromRect(screen.screens()[n - 1]))["Work"]; h.to_screen(hw, box); spin(400); r = win32gui.GetWindowRect(hw)
    check(f"moves a window to screen {n}", screen.screen_of(hw) == n and box[0] <= r[0] and r[2] <= box[2] and box[1] <= r[1] and r[3] <= box[3], r)
w.hide(); [t.join(40) for t in ts]; sys.stdout.flush(); os._exit(not ok)
