"""Draws on a whiteboard in the window in front, with its own shapes, and changes what is already there.

Excalidraw and tldraw both take Excalidraw's elements from the clipboard, so a drawing arrives at once and stays editable. Excalidraw also hands its elements back,
which lets Dive move, center, recolor or remove them. The clipboard is put back afterwards. Any other drawing program gets strokes with the mouse."""
import copy, json, re, time

import numpy as np
import win32clipboard, win32con

import sight, sketch

BOARDS = {"excalidraw": dict(l=16, t=104, r=16, b=70), "tldraw": dict(l=16, t=52, r=176, b=108)}  # what their own buttons cover, in points
PRIVATE = ("ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard")


def which(title):
    low = title.lower()
    return next((b for b in BOARDS if b in low), None)


class Clipboard:
    """Lends the clipboard for a moment. What was on it comes back, and nothing Dive puts there gets into the clipboard history."""

    def __enter__(self):
        self.kept = []
        self.open()
        try:
            f = 0
            while f := win32clipboard.EnumClipboardFormats(f):
                if f in (win32con.CF_BITMAP, win32con.CF_PALETTE, win32con.CF_METAFILEPICT, win32con.CF_ENHMETAFILE) or 0x0300 <= f < 0x0400:
                    continue  # handles rather than bytes; Windows makes the first again from the DIB
                try:
                    data = win32clipboard.GetClipboardData(f)
                except Exception:
                    continue
                if isinstance(data, (bytes, str)):
                    self.kept.append((f, data))
        finally:
            win32clipboard.CloseClipboard()
        return self

    def __exit__(self, *_):
        self.fill(self.kept)

    @staticmethod
    def open():
        for i in range(40):
            try:
                return win32clipboard.OpenClipboard()
            except Exception:
                time.sleep(.01)
        raise RuntimeError("another program is holding the clipboard")

    def fill(self, what, private=False):
        self.open()
        try:
            win32clipboard.EmptyClipboard()
            for f, data in what:
                win32clipboard.SetClipboardData(f, data)
            if private:
                for name in PRIVATE:
                    win32clipboard.SetClipboardData(win32clipboard.RegisterClipboardFormat(name), b"\0\0\0\0")
        finally:
            win32clipboard.CloseClipboard()

    def text(self):
        self.open()
        try:
            return win32clipboard.GetClipboardData(win32con.CF_UNICODETEXT) if win32clipboard.IsClipboardFormatAvailable(win32con.CF_UNICODETEXT) else ""
        finally:
            win32clipboard.CloseClipboard()


class Desk:
    """The real mouse, keyboard, clipboard and screen. tests/live_canvas.py brings its own for a hidden page."""

    def __init__(self, hands, grab):
        self.hands, self.grab, self.clip = hands, grab, None

    def __enter__(self):
        self.clip = Clipboard().__enter__()
        return self

    def __exit__(self, *a):
        self.hands.pause(.06) if not a[0] else None  # the page reads the clipboard a moment after the keys
        self.clip.__exit__()

    def key(self, combo):
        self.hands.keys(combo)
        self.hands.pause(.02)

    def move(self, x, y):
        self.hands.move(x, y)
        self.hands.pause(.03)

    def click(self, x, y):
        self.hands.click(x, y)
        self.hands.pause(.03)

    def press(self, combo, times):
        for _ in range(times):
            self.hands.keys(combo)
            self.hands.pause(.004)

    def pause(self, s):
        self.hands.pause(s)

    def paste(self, text):
        self.clip.fill([(win32con.CF_UNICODETEXT, text)], private=True)
        self.hands.keys("ctrl+v")

    def copy(self):
        self.clip.fill([(win32con.CF_UNICODETEXT, "")], private=True)
        self.hands.keys("ctrl+c")
        end = time.time() + 1.5
        while time.time() < end:
            self.hands.pause(.03)
            if got := self.clip.text():
                return got
        return ""


class Board:
    """area: the page in screen pixels. dpi: pixels for each point."""

    def __init__(self, kind, desk, area, dpi=1.0):
        self.kind, self.desk, self.area, self.dpi = kind, desk, area, dpi
        e = BOARDS[kind]
        self.free = (area[0] + e["l"] * dpi, area[1] + e["t"] * dpi, area[2] - e["r"] * dpi, area[3] - e["b"] * dpi)
        self.center = ((area[0] + area[2]) / 2, (area[1] + area[3]) / 2)
        self.elements, self.map, self.groups = [], None, []

    # --- seeing where things are ------------------------------------------------
    def picture(self):
        return np.asarray(self.desk.grab(tuple(int(v) for v in self.free)).convert("RGB"), np.int16)

    @staticmethod
    def spread(mask):
        """The box around what is set, or None."""
        ys, xs = np.nonzero(mask.any(1))[0], np.nonzero(mask.any(0))[0]
        return (int(xs[0]), int(ys[0]), int(xs[-1]) + 1, int(ys[-1]) + 1) if len(xs) else None

    def drawn(self, a=None):
        """Where there is something on the board, in screen pixels: whatever is not the color of the paper."""
        a = self.picture() if a is None else a
        kinds, many = np.unique(a[::4, ::4].reshape(-1, 3), axis=0, return_counts=True)
        box = self.spread(np.abs(a - kinds[many.argmax()]).max(2) > 24)
        return box and (box[0] + self.free[0], box[1] + self.free[1], box[2] + self.free[0], box[3] + self.free[1])

    def read_zoom(self):
        """Pixels for each unit of the board, from the percentage both programs show at the bottom left."""
        l, _, _, b = self.area
        corner = self.desk.grab((int(l), int(b - 64 * self.dpi), int(l + 190 * self.dpi), int(b))).convert("RGB")
        said = re.search(r"(\d{2,4})\s*%", " ".join(w[0] for line in sight.read(corner.resize((corner.width * 2, corner.height * 2))) for w in line))
        return int(said[1]) / 100 * self.dpi if said and 10 <= int(said[1]) <= 3000 else None

    @staticmethod
    def new(before, after):
        """What is on the board now that was not there before. Menus that went away do not count."""
        kinds, many = np.unique(after[::4, ::4].reshape(-1, 3), axis=0, return_counts=True)
        return (np.abs(after - before).max(2) > 24) & (np.abs(after - kinds[many.argmax()]).max(2) > 24)

    def settle(self, before=None, most=1.2):
        """Waits until the board changed (when there is a picture from before) and stands still."""
        end, last = time.time() + most, None
        while time.time() < end:
            self.desk.pause(.04)
            now = self.picture()
            if last is not None and np.abs(now - last).max() < 24 and (before is None or np.abs(now - before).max() > 24):
                return now
            last = now
        return self.picture()

    def ready(self):
        """Keyboard on the board, the selecting tool in hand, nothing selected."""
        l, t, r, b = self.free
        self.desk.click(l + (r - l) * .06, t + (b - t) * .62)
        for k in ("escape", "escape", "v"):
            self.desk.key(k)

    # --- adding -----------------------------------------------------------------
    def put(self, elements, middle):
        """Pastes elements so that their middle is there. Excalidraw centers a paste at the mouse, tldraw in the window."""
        x, y = min(max(middle[0], self.free[0] + 4), self.free[2] - 4), min(max(middle[1], self.free[1] + 4), self.free[3] - 4)
        self.desk.move(x, y)
        self.desk.paste(json.dumps({"type": "excalidraw/clipboard", "elements": elements, "files": self.files}))

    def add(self, items):
        """Draws items given in screen pixels. Returns the box they take on the screen."""
        l, t, r, b = self.free
        want = sketch.bounds(items)
        if want[2] - want[0] > r - l - 20 or want[3] - want[1] > b - t - 20:
            items = sketch.fit(items, (l + 10, t + 10, r - 10, b - 10))
        else:  # what lands outside the view is not seen by anyone
            items = sketch.resize(items, 1.0, max(0, l + 10 - want[0]) - max(0, want[2] - r + 10), max(0, t + 10 - want[1]) - max(0, want[3] - b + 10))
        want = sketch.bounds(items)
        middle, zoom = ((want[0] + want[2]) / 2, (want[1] + want[3]) / 2), self.read_zoom() or self.dpi
        self.ready()
        self.kind == "excalidraw" and self.desk.key("r")  # puts the welcome text away, which would swallow the paste
        for turn in range(2):
            self.desk.move(*middle)
            before = self.settle(most=.3)
            self.put(sketch.excalidraw(items, 1 / zoom, tldraw=self.kind == "tldraw"), middle)
            now = self.settle(before)
            if self.kind == "tldraw" and self.spread(self.new(before, now)):  # it is still selected, so the arrow keys carry it to its place, 10 units and then 1 at a time
                for far, keys in ((middle[0] - self.center[0], ("left", "right")), (middle[1] - self.center[1], ("up", "down"))):
                    tens, ones = divmod(round(abs(far) / zoom), 10)
                    self.desk.press("shift+" + keys[far > 0], tens)
                    self.desk.press(keys[far > 0], ones)
            self.desk.key("escape")
            after = self.settle(most=.5)
            got = self.spread(self.new(before, after))
            if not got:
                raise RuntimeError(f"{self.kind} did not take the drawing. Look at the screen: a menu or a dialog may be open" + (". If the browser asks whether tldraw may read the clipboard, tell the user to click Allow once" if self.kind == "tldraw" else ""))
            real = max(got[2] - got[0], got[3] - got[1]) / max(want[2] - want[0], want[3] - want[1], 1)
            inside = got[0] > 2 and got[1] > 2 and got[2] < after.shape[1] - 2 and got[3] < after.shape[0] - 2
            if turn or self.kind != "excalidraw" or not inside or .9 < real < 1.12 or max(want[2] - want[0], want[3] - want[1]) < 60:
                break
            zoom *= real  # the board is zoomed in or out: once more at the right size
            for _ in range(4):  # selecting counts as a step too
                self.desk.key("ctrl+z")
                if not self.spread(self.new(before, self.settle(most=.3))):
                    break
            self.desk.key("r")
        self.zoom = zoom
        return got[0] + self.free[0], got[1] + self.free[1], got[2] + self.free[0], got[3] + self.free[1]

    zoom, files = None, {}

    # --- changing what is there ---------------------------------------------------
    def read(self):
        """Everything on an Excalidraw board, with its place on the screen. Shapes that belong together count as one thing."""
        if self.kind != "excalidraw":
            raise RuntimeError("tldraw does not hand over its shapes. Change them there with clicks, drags and its own buttons")
        self.ready()
        self.desk.key("ctrl+a")
        raw = self.desk.copy()
        self.desk.key("escape")
        try:
            data = json.loads(raw or "{}")
            self.elements, self.files = [e for e in data["elements"] if not e.get("isDeleted")], data.get("files") or {}
        except (ValueError, KeyError, TypeError):
            self.elements, self.files = [], {}
        if not self.elements:
            self.groups, self.map = [], None
            return []
        self.map = self.fix()
        if self.map is None:  # part of it is out of view
            self.desk.key("shift+1")
            for _ in range(3):
                self.settle(most=1.0)
                self.desk.pause(.35)
                self.map = self.fix()
                if self.map:
                    break
                self.desk.key("ctrl+-")  # it fits the window, but part of it is behind the buttons
        if self.map is None:
            raise RuntimeError("could not tell where the drawing is on the screen")
        by, self.groups = {}, []
        for e in self.elements:
            key = (e.get("groupIds") or [None])[-1] or (e.get("containerId") if e["type"] == "text" else None) or e["id"]
            by.setdefault(key, []).append(e)
        for e in self.elements:  # words inside a shape that is itself in a group
            key = (e.get("groupIds") or [None])[-1]
            if key and e["id"] in by:
                by[key] += by.pop(e["id"])
        self.groups = list(by.values())
        return self.groups

    @staticmethod
    def extent(e):
        if e.get("points"):
            xs, ys = [p[0] for p in e["points"]], [p[1] for p in e["points"]]
            return e["x"] + min(xs), e["y"] + min(ys), e["x"] + max(xs), e["y"] + max(ys)
        return e["x"], e["y"], e["x"] + e["width"], e["y"] + e["height"]

    @classmethod
    def around(cls, elements):
        b = [cls.extent(e) for e in elements]
        return min(v[0] for v in b), min(v[1] for v in b), max(v[2] for v in b), max(v[3] for v in b)

    def fix(self):
        """How the board maps to the screen: (pixels per unit, x, y) from where the whole drawing is seen. None if part of it is out of view."""
        seen, all_ = self.drawn(), self.around(self.elements)
        if not seen or seen[0] < self.free[0] + 3 or seen[1] < self.free[1] + 3 or seen[2] > self.free[2] - 3 or seen[3] > self.free[3] - 3:
            return None
        w, h, u, v = all_[2] - all_[0], all_[3] - all_[1], seen[2] - seen[0], seen[3] - seen[1]
        k = (u - 2) / w if w > h else (v - 2) / h if h else self.dpi
        if all(e["type"] == "text" for e in self.elements):  # letters fill less than their line, so the zoom on its own button is the better guess
            k = min((.1, .2, .3, .4, .5, .6, .7, .8, .9, 1, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2, 2.5, 3, 4, 5), key=lambda z: abs(z * self.dpi - (u / w)) if w > h else abs(z * self.dpi - v / h)) * self.dpi
        elif not .72 < (max(u, 9) / max(w * k, 9)) < 1.4 or not .72 < (max(v, 9) / max(h * k, 9)) < 1.4:
            return None
        self.zoom = k
        return k, (seen[0] + seen[2]) / 2 - (all_[0] + all_[2]) / 2 * k, (seen[1] + seen[3]) / 2 - (all_[1] + all_[3]) / 2 * k

    def place(self, group):
        k, dx, dy = self.map
        l, t, r, b = self.around(group)
        return l * k + dx, t * k + dy, r * k + dx, b * k + dy

    def listing(self, to_view=lambda x, y: (x, y), k=1.0):
        """The things on the board for the model: number, kind, words, and x, y (top left), w, h in its own picture."""
        out = []
        for n, g in enumerate(self.groups[:120]):
            words = " ".join(" ".join(str(e.get("text", "")).split()) for e in g if e["type"] == "text")[:60]
            kinds = [e["type"] for e in g if e["type"] != "text" or len(g) == 1]
            l, t, r, b = self.place(g)
            x, y = to_view(l, t)
            ends = [next((str(i) for i, q in enumerate(self.groups) if any(e["id"] == g[0][s]["elementId"] for e in q)), "") if g[0].get(s) else "" for s in ("startBinding", "endBinding")]
            out.append(f"{n} {kinds[0] if len(set(kinds)) == 1 and len(kinds) == 1 else 'group'}{f' {words!r}' if words else ''} {x:.0f},{y:.0f} {(r - l) * k:.0f}x{(b - t) * k:.0f} {g[0].get('strokeColor', '')}{f' from {ends[0]} to {ends[1]}' if all(ends) else ''}")
        return "\n".join(out)

    def change(self, edits, items=()):
        """edits: {"n": number, list of numbers or "all"} with any of x, y (new top left), dx, dy, scale, w, h, color, fill, text, center, delete. Places are screen pixels."""
        if not self.map:
            raise ValueError("read the board first")
        k, ox, oy = self.map
        gone, middle = set(), lambda e: (e["x"] + e["width"] / 2, e["y"] + e["height"] / 2)
        was = {e["id"]: middle(e) for e in self.elements}
        for ed in edits:
            n = ed.get("n", "all")
            picked = list(range(len(self.groups))) if n == "all" else [int(i) for i in (n if isinstance(n, list) else [n])]
            if any(not 0 <= i < len(self.groups) for i in picked) or not picked:
                raise ValueError(f"there is no thing {n} on the board")
            es = [e for i in picked for e in self.groups[i]]
            if ed.get("delete"):
                gone |= {e["id"] for e in es}
                continue
            l, t, r, b = self.around(es)
            f = float(ed.get("scale") or 1)
            fx, fy = (float(ed["w"]) / k / max(r - l, 1) if ed.get("w") else f), (float(ed["h"]) / k / max(b - t, 1) if ed.get("h") else f)
            if fx != 1 or fy != 1:
                cx, cy = ((l + r) / 2, (t + b) / 2) if ed.get("scale") and ed.get("x") is None else (l, t)
                for e in es:
                    e["x"], e["y"], e["width"], e["height"] = cx + (e["x"] - cx) * fx, cy + (e["y"] - cy) * fy, e["width"] * fx, e["height"] * fy
                    if e.get("points"):
                        e["points"] = [[p[0] * fx, p[1] * fy, *p[2:]] for p in e["points"]]
                    if e.get("fontSize"):
                        e["fontSize"] = max(4, e["fontSize"] * min(fx, fy))
                l, t, r, b = self.around(es)
            dx, dy = float(ed.get("dx") or 0) / k, float(ed.get("dy") or 0) / k
            if ed.get("center"):
                how = str(ed["center"]).lower()
                dx += 0 if how == "down" else (self.center[0] - ox) / k - (l + r) / 2
                dy += 0 if how == "across" else (self.center[1] - oy) / k - (t + b) / 2
            if ed.get("x") is not None:
                dx += (float(ed["x"]) - ox) / k - l
            if ed.get("y") is not None:
                dy += (float(ed["y"]) - oy) / k - t
            for e in es:
                e["x"], e["y"] = e["x"] + dx, e["y"] + dy
                if ed.get("color"):
                    e["strokeColor"] = sketch.INK.get(str(ed["color"]).lower(), str(ed["color"]))
                if ed.get("fill") and e["type"] != "text":
                    e["backgroundColor"], e["fillStyle"] = ("transparent" if ed["fill"] == "none" else sketch.WASH.get(str(ed["fill"]).lower(), str(ed["fill"]))), "solid"
            if ed.get("text") is not None:
                said = next((e for e in es if e["type"] == "text"), None)
                if not said:
                    raise ValueError(f"thing {n} has no words. Add a text item instead")
                new, wide = str(ed["text"]), sketch.width(max(str(ed["text"]).split("\n"), key=len), said["fontSize"]) * 1.06
                said["x"] += (said["width"] - wide) / 2 if said.get("textAlign") == "center" else 0
                said.update(text=new, originalText=new, width=wide, height=said["fontSize"] * said.get("lineHeight", 1.25) * (new.count("\n") + 1))
        for e in self.elements:  # an arrow keeps hold of a box that moved
            ends = [i for i in ("startBinding", "endBinding") if e["type"] == "arrow" and e.get(i) and e[i]["elementId"] in was]
            if ends and np.allclose(was[e["id"]], middle(e)):
                at = {q["id"]: q for q in self.elements}
                tips = [[e["x"] + p[0], e["y"] + p[1]] for p in e["points"]]
                for i in ends:
                    n, box = 0 if i == "startBinding" else -1, at[e[i]["elementId"]]
                    now, old = middle(box), was[box["id"]]
                    tips[n] = [tips[n][0] + now[0] - old[0], tips[n][1] + now[1] - old[1]]
                    if len(tips) == 4:  # with corners: the next point stays level with this one
                        near, beside = (1 if n == 0 else -2), abs(e["points"][1][1]) < 1
                        tips[near][1 if beside else 0] = tips[n][1 if beside else 0]
                e["x"], e["y"] = tips[0]
                e["points"] = [[x - tips[0][0], y - tips[0][1]] for x, y in tips]
                xs, ys = zip(*e["points"])
                e["width"], e["height"] = max(xs) - min(xs), max(ys) - min(ys)
                if words := next((q for q in self.elements if q.get("containerId") == e["id"]), None):
                    a, b = tips[len(tips) // 2 - 1], tips[len(tips) // 2]
                    words["x"], words["y"] = (a[0] + b[0] - words["width"]) / 2, (a[1] + b[1] - words["height"]) / 2
        keep = [e for e in copy.deepcopy(self.elements) if e["id"] not in gone]
        for e in keep:
            e["boundElements"] = [q for q in e.get("boundElements") or [] if q["id"] not in gone]
            for end in ("startBinding", "endBinding"):
                if e.get(end) and e[end]["elementId"] in gone:
                    e[end] = None
        if items:
            keep += sketch.excalidraw([{**o, "size": o["size"]} for o in sketch.resize(items, 1.0, -ox, -oy)], 1 / k)
        self.ready()
        before = self.picture()
        self.desk.key("ctrl+a")
        self.desk.key("delete")
        self.settle(before)
        if not keep:
            return
        self.desk.key("r")
        l, t, r, b = self.around(keep)
        middle = ((l + r) / 2 * k + ox, (t + b) / 2 * k + oy)
        empty = self.settle(most=.3)
        self.put(keep, middle)
        self.settle(empty)
        self.desk.key("escape")
        if not self.drawn():  # never leave their drawing gone
            self.desk.key("ctrl+z")
            self.desk.key("ctrl+z")
            raise RuntimeError("the board did not take the change, so it was undone")
