"""What the glass of the Python version costs, on windows far off every screen. crates/glass/examples/cost.rs does the same with Rust. glass_cost.py first|rest|hold"""
import ctypes, os, random, sys, time
R = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); sys.path.insert(0, R)
import numpy as np, psutil, win32gui, win32ui
from PIL import Image
from PySide6.QtCore import QEventLoop, QTimer
from PySide6.QtWidgets import QApplication
qt = QApplication([]); me = psutil.Process(); mode = sys.argv[1]
def spin(s): l = QEventLoop(); QTimer.singleShot(int(s * 1000), l.quit); l.exec()
def memory(): return me.memory_info().private / 1048576
import glass, screen, sketch
big = mode != "first"; area = (-21000, 3000, -17160, 5160) if big else (-21000, 3000, -19800, 3800); screen.screens = lambda: [area]
W, PAGE = 1600, 6000; rng = random.Random(1); page = np.full((PAGE, W, 3), 250, np.uint8)
for row in range(20, PAGE - 20, 30):
    for word in range(18):
        if rng.random() < .6:
            x, long, g = 30 + word * 86, 20 + int(rng.random() * 55), 40 + int(rng.random() * 80)
            ys, xs = np.mgrid[row:row + 12, 0:long]; on = (xs // 4 + ys // 4) % 2 == 0; page[row:row + 12, x:x + long][on] = g
at = [0]
def grab(a): return Image.fromarray(page[a[1] - 3000 + at[0]:a[3] - 3000 + at[0], a[0] + 21000:a[2] + 21000])
def used(): t = me.cpu_times(); return t.user + t.system
def share(name, s): a, t = used(), time.perf_counter(); spin(s); print(f"{name}: {(used() - a) / (time.perf_counter() - t) * 100:.1f}% of a core", flush=True)
def inked():
    for p in G.panes.values():
        if not p.isVisible(): return False
        h = int(p.winId()); l, t, r, b = win32gui.GetWindowRect(h); d = win32gui.GetDC(0); dc = win32ui.CreateDCFromHandle(d); m = dc.CreateCompatibleDC(); bm = win32ui.CreateBitmap(); bm.CreateCompatibleBitmap(dc, r - l, b - t); m.SelectObject(bm)
        ctypes.windll.user32.PrintWindow(h, m.GetSafeHdc(), 2); raw = np.frombuffer(bm.GetBitmapBits(True), np.uint8).reshape(-1, 4)
        win32gui.DeleteObject(bm.GetHandle()); m.DeleteDC(); win32gui.ReleaseDC(0, d); return (raw[:, :3] > 60).any()
    return False
def marks():
    out = []
    for i in range(12):
        x, y = -20800 + i % 4 * 900, 3200 + i // 4 * 650; m = dict(shape=["circle", "box", "underline", "highlight"][i % 4], box=(x, y, x + 300, y + 80))
        if i % 3 == 0: m["label"] = "Look here"
        out.append(m)
    return out
before, began = memory(), time.perf_counter(); G = glass.Glass()
if G.follower: G.follower.grab, G.follower.owner, G.follower.frame = grab, lambda x, y: 1, lambda h: (-21000, 3000, -19400, 4200)
if not big:
    for i, name in enumerate(["first time", "again", "again", "again"]):
        t = began if i == 0 else time.perf_counter(); G.show(dict(marks=[dict(shape="circle", box=(-20800, 3200, -20500, 3300))]))
        while not inked(): qt.processEvents()
        print(f"{name}: ink after {(time.perf_counter() - t) * 1000:.0f} ms", flush=True); spin(.6); G.wipe(); spin(.5)
    os._exit(0)
print(f"memory before {before:.0f} MB, with the glass at hand {memory():.0f} MB"); a, t = used(), time.perf_counter()
G.show(dict(marks=marks())); spin(1.5); print(f"twelve marks appear: {(used() - a) * 1000:.0f} ms of processor time in {time.perf_counter() - t:.1f} s"); print(f"memory with marks {memory():.0f} MB", flush=True)
print("window", [win32gui.GetWindowRect(int(p.winId())) for p in G.panes.values()], flush=True)
if mode == "hold": print("pid", os.getpid(), flush=True); spin(15); os._exit(0)
share("marks at rest", 3); G.wipe(); spin(1); print(f"memory after wiping {memory():.0f} MB"); share("nothing shown", 2)
G.show(dict(marks=[m for m in marks() if m["box"][2] < -19400 and m["box"][3] < 4200], hwnd=1)); spin(1); share("following a page at rest, the PC in use", 3); spin(3.5); share("following a page at rest, nobody there", 3)
a, t, late = used(), time.perf_counter(), []
while time.perf_counter() - t < 2: at[0] = int((time.perf_counter() - t) * 400); spin(.008); late.append(abs(G.marks[0]["dy"] + at[0]))
late.sort(); print(f"scrolling: {(used() - a) / (time.perf_counter() - t) * 100:.1f}% of a core, half the time at most {late[len(late) // 2]:.0f} px behind"); G.wipe(); spin(22); print(f"memory 20 s after the last mark {memory():.0f} MB")
chart = dict(way="down", nodes=[f"Step number {i} of the plan" for i in range(12)], links=[[0, 1, "yes"], [0, 2, "no"], [1, 3], [2, 4], [3, 5], [4, 6], [6, 0, "again"]])
t = time.perf_counter(); [sketch.flow(chart, 1.0) for _ in range(200)]; print(f"a chart of twelve: {(time.perf_counter() - t) * 5:.3f} ms", flush=True); os._exit(0)
