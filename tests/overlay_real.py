"""The real window at its real place for a few seconds: focus, mouse, capture. It moves no mouse and presses no keys.
The part that opens the panel takes the keyboard for a second, so it only runs when the PC has been idle for 20 seconds."""
import ctypes, json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import app as A, win32api, win32gui, win32con
from ctypes.wintypes import POINT, HWND
from PySide6.QtCore import QEventLoop, QTimer
from PySide6.QtWidgets import QApplication
qt = QApplication([]); bridge = A.Bridge(); ok = True
def spin(ms): l = QEventLoop(); QTimer.singleShot(ms, l.quit); l.exec()
def check(name, good): global ok; ok &= bool(good); print("PASS" if good else "FAIL", name)
spot = [0, 0]; real = A.user32.GetCursorPos
def fake(ref): ref._obj.x, ref._obj.y = spot; return 1
A.user32.GetCursorPos = fake
w = A.Shape(bridge); hover = []; asked = []
def called(name, value):
    if name == "shape": w.box, w.cursor = json.loads(value), None
    elif name == "panel" and value == "false": w.shut()
    elif name == "answer": asked.append(value)
bridge.called.connect(called); bridge.event.connect(lambda s: hover.append(json.loads(s)["on"]) if '"hover"' in s else None)
def st(phase, text="", running=False, mark=True):
    m = dict(type="state", phase=phase, text=text, hint="", running=running, idleMark=mark); w.follow(m); bridge.event.emit(json.dumps(m))
game = A.game_in_front()
if game:
    st("idle"); spin(1200); check("stays away while a game fills the screen", not w.isVisible()); A.game_in_front = lambda: False
front = win32gui.GetForegroundWindow(); st("starting", "Starting"); spin(1500); st("idle"); spin(700)
h = int(w.winId()); r = win32gui.GetWindowRect(h); k = w.devicePixelRatioF()
def at(x, y): return win32gui.GetAncestor(win32gui.WindowFromPoint((int(r[0] + x * k), int(r[1] + y * k))), 2) == h
def go(x, y): spot[:] = [int(r[0] + x * k), int(r[1] + y * k)]; spin(130)
c = w.SIZE[0] / 2, 56
info = win32api.GetMonitorInfo(win32api.MonitorFromWindow(front, 2)); work = info["Work"]; r2 = win32api.GetMonitorInfo(win32api.MonitorFromWindow(h, 2))["Monitor"]
check("on the screen with the active window", r2 == info["Monitor"])
check("sits on the top edge of the work area", abs(r[1] - work[1]) <= 1)
check("appearing keeps the focus where it was", win32gui.GetForegroundWindow() == front)
go(40, 300); check("mouse passes through beside the shape", not at(40, 300) and not at(*c))
go(*c); spin(500); check("mouse reaches the shape", at(*c) and hover[-1:] == [True]); check("still no focus taken", win32gui.GetForegroundWindow() == front)
st("working", "Open Notepad", True); spin(300); check("mouse passes through while a task runs", not at(*c))
st("asking", "Deletes 14 files", True); spin(500); go(c[0], c[1] + 50); check("mouse reaches Allow and Cancel", at(c[0], c[1] + 50)); check("no-activate while asking", win32gui.GetWindowLong(h, win32con.GWL_EXSTYLE) & 0x08000000)
import mss, screen
from PIL import Image
def orange(img): return sum(1 for p in img.crop((int(img.width / 2) - 200, 0, int(img.width / 2) + 200, 170)).resize((200, 85)).getdata() if abs(p[0] - 255) < 14 and abs(p[1] - 210) < 14 and abs(p[2] - 63) < 20)
mon = screen.screens()[screen.screen_of(h) - 1]; g = mss.MSS().grab({"left": mon[0], "top": mon[1], "width": mon[2] - mon[0], "height": mon[3] - mon[1]})
check("shows in recordings and screen shares", orange(Image.frombytes("RGB", g.size, g.bgra, "raw", "BGRX")) > 500); check("Dive's own look leaves it out", orange(screen.grab(mon)) == 0)
spot[:] = [r[0] - 50, r[3]]; st("idle", mark=False); spin(1000); check("leaves the screen when asked to", not w.isVisible())
idle = (win32api.GetTickCount() - win32api.GetLastInputInfo()) / 1000
if idle < 20 or game: print(f"SKIP panel focus: PC in use (idle {idle:.0f} s, game in front: {game})")
else:
    front = win32gui.GetForegroundWindow(); w.open(); spin(600); check("panel has the keyboard", win32gui.GetForegroundWindow() == h and w.isActiveWindow())
    w.page().runJavaScript("document.activeElement.tagName", lambda v: check("cursor in the command box", v == "INPUT")); spin(100)
    w.page().runJavaScript("window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}))"); spin(500); check("closing gives the keyboard back", win32gui.GetForegroundWindow() == front and not w.panel)
sys.stdout.flush(); os._exit(0 if ok else 1)
