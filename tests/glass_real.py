"""The real overlay for about six seconds, on a small window of this test that never takes the keyboard: follows, lets the mouse through, is in recordings, and what it costs."""
import ctypes, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import numpy as np, win32gui
from PySide6.QtCore import QEventLoop, Qt, QTimer
from PySide6.QtWidgets import QApplication, QLabel, QScrollArea
import glass, screen, sight
qt = QApplication([]); u32 = ctypes.windll.user32; bad = 0
def spin(ms): l = QEventLoop(); QTimer.singleShot(ms, l.quit); l.exec()
def check(n, ok, more=""): global bad; bad += not ok; print("PASS" if ok else "FAIL", n, more, flush=True)
front = win32gui.GetForegroundWindow()
w = QScrollArea(); w.setWindowFlags(Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.WindowDoesNotAcceptFocus); w.setAttribute(Qt.WA_ShowWithoutActivating)
w.setVerticalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
t = QLabel("\n".join(f"Row {i} of the test, order {i * 37 % 91}" + (" has gold in it" if i % 3 == 0 else " has nothing") for i in range(70))); t.setStyleSheet("font: 15px 'Segoe UI'; background: white; color: #222; padding: 10px; line-height: 150%"); w.setWidget(t)
s = qt.primaryScreen().availableGeometry(); w.setGeometry(s.right() - 440, s.bottom() - 520, 420, 500); w.show(); spin(350)
h = int(w.winId()); r = win32gui.GetWindowRect(h); G = glass.Glass()
t0 = time.time(); spots = [(a + r[0], b + r[1], c + r[0], d + r[1]) for a, b, c, d in sight.find(sight.read(screen.grab(r)), "gold")]; took = time.time() - t0
clean = np.asarray(screen.grab(r), np.int16)
G.show(dict(marks=[dict(shape="circle", box=b, color="red") for b in spots], hwnd=h, words="gold")); spin(1100)
inked = np.asarray(screen.grab(r), np.int16); diff = np.abs(inked - clean).max(2) > 40
check("circles are on the screen and in a recording", len(spots) > 5 and diff.sum() > 600, f"{len(spots)} found in {took * 1000:.0f} ms, {diff.sum()} pixels")
check("the keyboard stayed where it was", win32gui.GetForegroundWindow() == front or win32gui.GetForegroundWindow() not in [int(p.winId()) for p in G.panes.values()])
pane = next(iter(G.panes.values())); area = pane.area; at = win32gui.GetWindowRect(int(pane.winId())); check("the glass covers its screen exactly", at == tuple(area), f"{at} {area}")
x, y = int(spots[0][0] + 5), int((spots[0][1] + spots[0][3]) / 2); check("the mouse goes through", glass.owner(x, y) == h)
idle0 = time.process_time(); spin(1000); idle = time.process_time() - idle0
bar, frames, c0, t0, late = w.verticalScrollBar(), 0, time.process_time(), time.time(), []
m = next(m for m in G.marks if m["on"]); was, v0 = m["dy"], bar.value(); k = w.devicePixelRatioF()
while time.time() - t0 < 1.2: bar.setValue(v0 + int(260 * min(1, (time.time() - t0) / 1))); spin(8); late.append(abs((m["dy"] - was) + (bar.value() - v0) * k))
cost = (time.process_time() - c0) / (time.time() - t0); late.sort(); spin(900)
want = [(a + r[0], b + r[1], c + r[0], d + r[1]) for a, b, c, d in sight.find(sight.read(glass.without(screen.grab(r), r, [dict(q) for q in G.marks])), "gold")]
got = [[v + q["dx" if i % 2 == 0 else "dy"] for i, v in enumerate(glass.bounds(q))] for q in G.marks if q["on"]]
near = sum(any(abs(a[0] - b[0]) < 6 and abs(a[1] - b[1]) < 6 for b in got) for a in want)
check("after scrolling every word has its circle", near >= len(want) - 1 and len(got) <= len(want) + 1, f"{near} of {len(want)}, {len(got)} circles; while scrolling half the time at most {late[len(late) // 2]:.0f} px behind")
w.move(w.x() - 60, w.y() - 40); spin(500); r2 = win32gui.GetWindowRect(h); got = [q["dx"] + q["box"][0] for q in G.marks if q["on"]]; check("it moves along with the window", all(r2[0] < g < r2[2] for g in got) and got)
w.hide(); spin(400); check("gone when the window is", not [q for q in G.marks if q["on"]]); G.wipe(); spin(300); check("cleared", not G.marks and all(p.isHidden() for p in G.panes.values()))
print(f"processor, share of one core: {idle * 100:.0f}% while resting on the page, {cost * 100:.0f}% while scrolling"); print("all good" if not bad else f"{bad} failed"); sys.stdout.flush(); os._exit(bool(bad))
