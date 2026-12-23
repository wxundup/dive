"""Drawings, answers with a picture, and the lent clipboard. The clipboard test runs in a window station of its own, so the user's clipboard is never touched."""
import os, subprocess, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from PySide6.QtWidgets import QApplication
qt = QApplication.instance() or QApplication([])
import agent, canvas, cloud, sight, sketch

LEND = r'''
import sys; sys.path.insert(0, ".")
import win32service, win32con, win32clipboard as c
s = win32service.CreateWindowStation(None, 0, 0x37F, None); s.SetProcessWindowStation(); d = win32service.CreateDesktop("t", 0, 0x1FF, None); d.SetThreadDesktop()
import canvas
def put(items): canvas.Clipboard().fill(items)
def get(f):
    c.OpenClipboard(); v = c.GetClipboardData(f) if c.IsClipboardFormatAvailable(f) else None; c.CloseClipboard(); return v
html = c.RegisterClipboardFormat("HTML Format")
put([(win32con.CF_UNICODETEXT, "mine é"), (html, b"<b>mine</b>")])
with canvas.Clipboard() as clip:
    clip.fill([(win32con.CF_UNICODETEXT, "Dive's")], private=True); assert clip.text() == "Dive's"
    assert get(c.RegisterClipboardFormat("CanIncludeInClipboardHistory")) is not None
assert get(win32con.CF_UNICODETEXT) == "mine é" and get(html).rstrip(b"\0") == b"<b>mine</b>", "not put back"
try:
    with canvas.Clipboard() as clip: clip.fill([(win32con.CF_UNICODETEXT, "x")]); raise KeyError
except KeyError: pass
assert get(win32con.CF_UNICODETEXT) == "mine é"; print("ok")
'''

class View: size = (1000, 500)

class Test(unittest.TestCase):
    def test_flow_never_overlaps(self):
        for way in ("down", "right"):
            items = sketch.flow({"way": way, "nodes": ["a", {"text": "is it so?", "shape": "diamond"}, "b", "c", "d", "left out"], "links": [[0, 1], [1, 2, "yes"], [1, 3, "no"], [2, 4], [0, 4], [4, 0, "again"], [3, 3]]})
            boxes = [o["box"] for o in items if "box" in o]
            for i, a in enumerate(boxes):
                for b in boxes[i + 1:]: self.assertTrue(a[2] <= b[0] or b[2] <= a[0] or a[3] <= b[1] or b[3] <= a[1])
            self.assertTrue(any(o.get("link") == (4, 5) for o in items))  # the one without a link follows the one before
    def test_flow_refuses(self):
        for bad in ({}, {"nodes": ["a"], "links": [[0, 4]]}):
            with self.assertRaises(ValueError): sketch.flow(bad)
    def test_items(self):
        for bad in ([{"t": "blob"}], [{"t": "rect", "x": 1, "y": 1}], [{"t": "arrow", "points": [[1, 2]]}], [{"t": "text", "x": 1, "y": 2}], [{"t": "rect", "x": "a", "y": 1, "w": 2, "h": 2}], [{"t": "ellipse", "x": 1, "y": 1, "w": float("inf"), "h": 2}], []):
            with self.assertRaises(ValueError): sketch.clean(bad)
    def test_excalidraw(self):
        out = sketch.excalidraw(sketch.flow({"nodes": ["a", "b"], "links": [[0, 1, "x"]]})); ids = {e["id"]: e for e in out}
        self.assertEqual(len(ids), len(out))
        for e in out:
            if e["type"] == "text": self.assertIn(e["id"], [b["id"] for b in ids[e["containerId"]]["boundElements"]])
            if e["type"] == "arrow": self.assertIn(e["startBinding"]["elementId"], ids)
        self.assertTrue(all(e["fontSize"] in (16, 20, 28, 36) for e in sketch.excalidraw(sketch.flow({"nodes": ["a", "b"], "links": [[0, 1, "x"]]}), 1.3, tldraw=True) if e["type"] == "text"))
    def test_card(self):
        self.assertEqual(sketch.card({"title": "T", "view": {"kind": "bars", "items": [["a", "3"]]}})["view"]["items"], [("a", 3.0)])
        for bad in ({}, {"view": {"kind": "pie", "items": []}}, {"title": "x"}, {"view": {"kind": "bars", "items": [["a", "many"]]}}, {"view": {"kind": "table"}}):
            with self.assertRaises(ValueError): sketch.card(bad)
    def test_grid(self):
        a = cloud.to_pixels({"a": "draw", "items": [{"t": "rect", "x": 500, "y": 500, "w": 100, "h": 100}, {"t": "line", "points": [[0, 0], [1000, 1000]]}]}, View)
        self.assertEqual([a["items"][0][k] for k in "xywh"], [500, 250, 100, 50]); self.assertEqual(a["items"][1]["points"][1], [1000, 500])
        a = cloud.to_pixels({"a": "mark", "x": 100, "y": 100, "w": 50, "h": 50}, View); self.assertEqual([a[k] for k in "xywh"], [100, 50, 50, 25])
        self.assertEqual(cloud.to_pixels({"a": "board", "edit": [{"n": 1, "dy": -100}]}, View)["edit"][0]["dy"], -50)
    def test_words(self):
        line = [("Mari", 0, 0, 30, 12), ("gold", 31, 0, 60, 12), ("gold,", 80, 0, 110, 12), ("G0LD", 120, 0, 150, 12)]
        self.assertEqual([b[0] for b in sight.find([line], "gold")], [80, 120]); self.assertEqual(sight.find([line], "silver"), [])
    def test_clear(self):
        for t in ("clear the drawings", "remove those circles", "get rid of all the arrows", "clear my screen", "erase everything you drew"): self.assertTrue(agent.CLEAR.match(t), t)
        for t in ("clear the search field", "delete the email", "clear", "remove the circle from my drawing in paint"): self.assertFalse(agent.CLEAR.match(t), t)
    def test_a_correction_replaces_what_dive_wrote(self):
        a = object.__new__(agent.Agent); a.t0 = 2.0; a.typed = "The meeting is on Monday", 1.0
        def field(v): a.view = type("V", (), {"elements": [("edit", "Text", 0, 0, 100, 100, f"value={v!r} focused")]})
        new = lambda t: a._corrects({"text": t}, (5, 5))
        field("The meeting is on Monday"); self.assertTrue(new("The meeting is on Tuesday")); self.assertFalse(new("Bring the slides")); self.assertFalse(new("The meeting is on Monday"))
        field("My own notes. The meeting is on Monday"); self.assertFalse(new("The meeting is on Tuesday"))  # their text is there too
        field("The meeting is on Monday"); a.t0 = 1.0; self.assertFalse(new("The meeting is on Tuesday"))  # two lines of one command
    def test_which(self): self.assertEqual([canvas.which(t) for t in ("Excalidraw Whiteboard - Google Chrome", "tldraw • very good", "Gmail")], ["excalidraw", "tldraw", None])
    def test_clipboard_comes_back(self):
        r = subprocess.run([sys.executable, "-X", "utf8", "-c", LEND], capture_output=True, text=True, timeout=30, cwd=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); self.assertEqual(r.stdout.strip(), "ok", r.stderr[-600:])
unittest.main()
