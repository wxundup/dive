"""Draws on the real excalidraw.com and tldraw.com in a hidden window with made-up drawings. live_canvas.py excalidraw | tldraw [zoom]"""
import json, sys, threading
from web import *
from PIL import Image
import canvas, sketch
site = sys.argv[1] if len(sys.argv) > 1 else "excalidraw"; W, H = 1280, 860; bad = 0
page = Page({"excalidraw": "https://excalidraw.com/", "tldraw": "https://www.tldraw.com/"}[site], W, H); spin(6500)
page.js("(()=>{const c=navigator.clipboard;for(const k of ['read','readText'])c[k]=()=>Promise.reject(new Error('no'))})()")  # nobody is there to answer the browser's question
class Hidden:
    """The page's own mouse, keyboard and clipboard events, instead of the real ones."""
    def __enter__(s): return s
    def __exit__(s, *_): pass
    def grab(s, b): return Image.fromarray(np.ascontiguousarray(page.picture())).crop(b)
    def pause(s, t): spin(max(1, t * 1000))
    def move(s, x, y): s.at = (x, y); page.mouse(QEvent.MouseMove, x, y); spin(30)
    def click(s, x, y): page.click(x, y); spin(60)
    def key(s, combo, rest=40):
        if combo == "shift+1": page.js("for(const t of ['keydown','keyup'])document.dispatchEvent(new KeyboardEvent(t,{key:'!',code:'Digit1',shiftKey:true,bubbles:true,cancelable:true}))"); return spin(60)
        *mods, k = combo.split("+"); m = Qt.NoModifier
        for q in mods: m |= {"ctrl": Qt.ControlModifier, "shift": Qt.ShiftModifier}[q]
        for kind in (QEvent.KeyPress, QEvent.KeyRelease): qt.sendEvent(page.to(), QKeyEvent(kind, KEY.get(k) or ord(k.upper()), m, "" if k in KEY or m == Qt.ControlModifier else "!" if combo == "shift+1" else k))
        spin(rest)
    def press(s, combo, times):  # a made-up Qt key has no hardware code, which tldraw wants for its arrows
        k, sh = "Arrow" + combo.split("+")[-1].title(), str("shift" in combo).lower()
        page.js(f"window._go=async()=>{{const f=(t,k,s)=>document.activeElement.dispatchEvent(new KeyboardEvent(t,{{key:k,code:k=='Shift'?'ShiftLeft':k,shiftKey:s,bubbles:true,cancelable:true}}));if({sh})f('keydown','Shift',true);for(let i=0;i<{times};i++){{f('keydown','{k}',{sh});f('keyup','{k}',{sh});await new Promise(r=>setTimeout(r,4))}};if({sh})f('keyup','Shift',false)}};_go()"); spin(120 + times * 9)
    def paste(s, text): page.js("(()=>{const d=new DataTransfer();d.setData('text/plain'," + json.dumps(text) + ");(document.activeElement||document.body).dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}))})()"); spin(60)
    def copy(s): return page.js("(()=>{const d=new DataTransfer();(document.activeElement||document.body).dispatchEvent(new ClipboardEvent('copy',{clipboardData:d,bubbles:true,cancelable:true}));return d.getData('text/plain')})()") or ""
def check(name, ok, more=""): global bad; bad += not ok; print("PASS" if ok else "FAIL", name, more, flush=True)
n = 0
def shot(): global n; n += 1; Image.fromarray(np.ascontiguousarray(page.picture())).save(f"bench/shots/{site}-{n}.png")
desk = Hidden(); board = canvas.Board(site, desk, (0, 0, W, H)); mid = lambda b: ((b[0] + b[2]) / 2, (b[1] + b[3]) / 2)
near = lambda a, b, d: abs(a[0] - b[0]) < d and abs(a[1] - b[1]) < d
chart = {"nodes": ["Mail arrives", {"text": "From a person?", "shape": "diamond"}, "Reply today", {"text": "Archive it", "color": "gray"}, "Done"], "links": [[0, 1], [1, 2, "yes"], [1, 3, "no"], [2, 4], [3, 4], [4, 0, "next one"]]}
if len(sys.argv) > 2: [desk.key("ctrl+-") for _ in range(int(sys.argv[2]))]
f = board.free; items = sketch.fit(sketch.flow(chart, roomy=1.25 if site == 'tldraw' else 1), (f[0] + 20, f[1] + 10, f[2] - 20, f[3] - 10)); want = sketch.bounds(items)
shot(); t = time.time()
try: got = board.add(items)
except RuntimeError as e: shot(); print(e, page.js('document.activeElement.className')); sys.stdout.flush(); os._exit(1)
took = time.time() - t; shot()
check("a flowchart arrives, in place and at size", near(mid(got), mid(want), 30) and .85 < (got[3] - got[1]) / (want[3] - want[1]) < 1.5, f"{[round(v) for v in got]} wanted {[round(v) for v in want]}, {took:.1f} s")
if site == "excalidraw":
    groups = board.read(); print(board.listing()); check("it reads the board back", len(groups) == 11, f"{len(groups)} things")
    names = {" ".join(e.get("text", "") for e in g if e["type"] == "text").replace("\n", " "): i for i, g in enumerate(groups)}
    a = board.place(groups[names["Done"]]); board.change([{"n": names["Done"], "dx": 150, "dy": -20, "color": "red"}, {"n": names["Reply today"], "delete": True}], sketch.clean([{"t": "ellipse", "x": 60, "y": 300, "w": 160, "h": 90, "text": "Added", "fill": "yellow"}])); shot()
    groups = board.read(); names = {" ".join(e.get("text", "") for e in g if e["type"] == "text").replace("\n", " "): i for i, g in enumerate(groups)}; b = board.place(groups[names["Done"]])
    check("one thing moved, one left, one was added", near((a[0] + 150, a[1] - 20), b[:2], 6) and "Reply today" not in names and "Added" in names and near(board.place(groups[names["Added"]])[:2], (60, 300), 8), f"moved {b[0] - a[0]:.0f},{b[1] - a[1]:.0f}")
    board.change([{"n": "all", "delete": True}]); spin(300); board.add(sketch.clean([{"t": "text", "x": 200, "y": 560, "text": "Hello there", "size": 30}])); board.read(); board.change([{"n": 0, "center": True, "dy": -60}]); spin(200); shot(); d = board.drawn()
    check("“center it and put it slightly above”", d is not None and near(mid(d), (W / 2, H / 2 - 60), 10), f"middle at {[round(v) for v in mid(d)]}, asked {W // 2},{H // 2 - 60}")
if site == "tldraw":
    got = board.add(sketch.clean([{"t": "ellipse", "x": 100, "y": 420, "w": 160, "h": 90, "text": "Here", "color": "green"}, {"t": "arrow", "points": [[190, 520], [300, 640]]}])); shot(); check("a second drawing lands where it was asked", near(got[:2], (100, 420), 14), f"{[round(v) for v in got]}")
if site == "excalidraw":
    board.change([{"n": "all", "delete": True}]); board.zoom = None; got = board.add(sketch.clean([{"t": "rect", "x": 900, "y": 1500, "w": 200, "h": 90, "text": "Out of view"}])); check("what was asked outside the view lands inside", got[3] < f[3] + 5, f"{[round(v) for v in got]}")
    desk.move(300, 300); board.put(sketch.excalidraw(sketch.clean([{"t": "rect", "x": 0, "y": 0, "w": 2600, "h": 1900, "text": "Huge", "size": 60}])), (640, 430)); spin(400); desk.key("escape"); t = time.time(); groups = board.read(); b = [round(v) for v in board.place(groups[-1])]; shot()
    check("a board larger than the window is brought into view and read", len(groups) == 2 and b[0] >= f[0] and b[3] <= f[3], f"{b}, {time.time() - t:.1f} s")
print("all good" if not bad else f"{bad} failed"); sys.stdout.flush(); os._exit(bool(bad))
