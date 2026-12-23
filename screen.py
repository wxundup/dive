"""What the model sees: a screenshot of one screen plus the controls in the window in front there."""
import base64, io, queue, threading, time
from dataclasses import dataclass, field

import comtypes, comtypes.client
import mss, win32api, win32con, win32gui, win32ui
from PIL import Image, ImageChops, ImageDraw

WIDTH = 1568
MAX_ELEMENTS = 160
ROLES = {50000: "button", 50002: "checkbox", 50003: "combobox", 50004: "edit", 50005: "link", 50007: "item",
         50011: "menuitem", 50013: "radio", 50015: "slider", 50019: "tab", 50024: "treeitem", 50029: "cell",
         50030: "document", 50031: "splitbutton", 50020: "text"}


@dataclass
class View:
    jpeg: str
    size: tuple
    origin: tuple
    scale: float
    title: str
    hwnd: int
    elements: list = field(default_factory=list)  # (role, name, left, top, right, bottom, state) in screen pixels
    shot: object = None  # the full picture, only shrunk and encoded when the model needs it
    at: float = field(default_factory=time.time)
    screen: int = 1
    mouse: tuple = ()  # where their mouse is, in screen pixels
    selected: str = ""  # the words they selected in the window in front

    def picture(self, width=WIDTH):
        """The screenshot as base64. Coordinates follow the size that was sent."""
        if self.shot:
            img = self.shot
            self.scale = min(1.0, width / img.width, width / img.height)
            small = img.resize((round(img.width * self.scale), round(img.height * self.scale)), Image.BILINEAR) if self.scale < 1 else img
            buf = io.BytesIO()
            small.save(buf, "JPEG", quality=72)
            self.jpeg, self.size = base64.b64encode(buf.getvalue()).decode(), small.size
        return self.jpeg

    def controls(self):
        """How many named things there are to act on. Few means the app does not describe itself."""
        return sum(1 for e in self.elements if e[1] and e[0] not in ("text", "document"))

    def to_screen(self, x, y):
        x, y = min(max(float(x), 0), self.size[0] - 1), min(max(float(y), 0), self.size[1] - 1)
        return self.origin[0] + x / self.scale, self.origin[1] + y / self.scale

    def label_at(self, x, y):
        """Name of the smallest control under a screen point."""
        hits = [e for e in self.elements if e[2] <= x <= e[4] and e[3] <= y <= e[5]]
        return min(hits, key=lambda e: (e[4] - e[2]) * (e[5] - e[3]))[1] if hits else ""

    def listing(self):
        rows = []
        for i, (role, name, l, t, r, b, *state) in enumerate(self.elements):
            x, y = ((l + r) / 2 - self.origin[0]) * self.scale, ((t + b) / 2 - self.origin[1]) * self.scale
            rows.append(f"{i} {role} {name!r} {x:.0f},{y:.0f}" + (f" {state[0]}" if state and state[0] else ""))
        return "\n".join(rows)


own = {}  # name: (left, top, right, bottom) of what Dive itself shows. It can be recorded and shared, so Dive has to look past it here.


def without_us(img, mon, only=""):
    """Paints over what Dive shows, so it neither reads itself nor waits for its own animation to end. only: just the ones that start with this."""
    kx, ky = img.width / (mon[2] - mon[0]), img.height / (mon[3] - mon[1])
    for name, box in list(own.items()):
        if box and name.startswith(only) and box[0] < mon[2] and box[2] > mon[0] and box[1] < mon[3] and box[3] > mon[1]:
            ImageDraw.Draw(img).rectangle([(box[0] - mon[0]) * kx, (box[1] - mon[1]) * ky, (box[2] - mon[0]) * kx, (box[3] - mon[1]) * ky], fill=128 if img.mode == "L" else (128, 128, 128))
    return img


def screens():
    """All screens as (left, top, right, bottom). The main one comes first, the others from left to right."""
    return sorted((m[2] for m in win32api.EnumDisplayMonitors()), key=lambda r: (r[:2] != (0, 0), r[0], r[1]))


def at(x, y):
    """The screen this place is on."""
    return next((s for s in screens() if s[0] <= x < s[2] and s[1] <= y < s[3]), screens()[0])


def screen_of(hwnd):
    """The number of the screen a window is on, counting from 1."""
    try:
        box = win32api.GetMonitorInfo(win32api.MonitorFromWindow(hwnd, 2))["Monitor"]
    except win32api.error:  # the window is gone
        return 1
    return next((i for i, r in enumerate(screens(), 1) if r == box), 1)


def describe_screens():
    """Empty with one screen."""
    all_, out = screens(), []
    if len(all_) < 2:
        return ""
    for i, r in enumerate(all_, 1):
        side = "main" if i == 1 else "left of main" if r[2] <= 0 else "right of main" if r[0] >= all_[0][2] else "above main" if r[3] <= 0 else "below main"
        out.append(f"{i} ({side}, {r[2] - r[0]}x{r[3] - r[1]})")
    return "Screens: " + ", ".join(out)


def put_value(U, auto, x, y, value):
    e, up = auto.ElementFromPoint(U.tagPOINT(int(x), int(y))), auto.ControlViewWalker
    for _ in range(4):  # the point may be on a part of it, such as the knob
        if not e:
            break
        if p := e.GetCurrentPattern(U.UIA_RangeValuePatternId):
            p = p.QueryInterface(U.IUIAutomationRangeValuePattern)
            low, high = p.CurrentMinimum, p.CurrentMaximum
            if p.CurrentIsReadOnly:
                raise RuntimeError("this control is read only")
            want = low + (high - low) * float(str(value)[:-1]) / 100 if str(value).endswith("%") else float(value)
            if not low <= want <= high:
                raise RuntimeError(f"it goes from {low:g} to {high:g}")
            p.SetValue(want)
            time.sleep(0.06)
            now = p.CurrentValue
            if abs(now - want) > max((high - low) / 50, p.CurrentSmallChange or 0):
                raise RuntimeError(f"it ignored the value and is at {now:g}, from {low:g} to {high:g}. Drag it, or click it and use the arrow keys")
            return f"{now:g}"
        e = up.GetParentElement(e)
    raise RuntimeError("this control does not take a value directly. Drag it, or click it and use the arrow keys")


class Eyes:
    def __init__(self):
        self._jobs = queue.Queue()
        threading.Thread(target=self._uia_loop, daemon=True).start()

    def _uia_loop(self):
        comtypes.CoInitializeEx(comtypes.COINIT_MULTITHREADED)
        comtypes.client.GetModule("UIAutomationCore.dll")
        from comtypes.gen import UIAutomationClient as U
        auto = comtypes.client.CreateObject(U.CUIAutomation8, interface=U.IUIAutomation2)
        auto.ConnectionTimeout = auto.TransactionTimeout = 700
        cache = auto.CreateCacheRequest()
        for p in (U.UIA_NamePropertyId, U.UIA_ControlTypePropertyId, U.UIA_BoundingRectanglePropertyId, U.UIA_IsOffscreenPropertyId,
                  U.UIA_ValueValuePropertyId, U.UIA_ToggleToggleStatePropertyId, U.UIA_SelectionItemIsSelectedPropertyId, U.UIA_HasKeyboardFocusPropertyId,
                  U.UIA_IsPasswordPropertyId, U.UIA_IsEnabledPropertyId):
            cache.AddProperty(p)
        # Only what is in view and of use, picked out by the app itself. A long page is read three times as fast as when Dive leaves out the rest
        useful = None
        for kind in ROLES:
            one = auto.CreatePropertyCondition(U.UIA_ControlTypePropertyId, kind)
            useful = auto.CreateOrCondition(useful, one) if useful else one
        useful = auto.CreateAndCondition(auto.CreateAndCondition(auto.CreatePropertyCondition(U.UIA_IsOffscreenPropertyId, False), useful), auto.ControlViewCondition)

        def state(e, role):
            """What a picture would show about a control: its text, on or off, chosen, focused."""
            get, out = e.GetCachedPropertyValue, []
            if role in ("edit", "combobox", "slider") and not get(U.UIA_IsPasswordPropertyId):
                value = " ".join(str(get(U.UIA_ValueValuePropertyId) or "").split())
                out.append(f"value={value[:80]!r}")
            if role == "checkbox":
                out.append({0: "off", 1: "on"}.get(get(U.UIA_ToggleToggleStatePropertyId), ""))
            if role in ("radio", "tab", "item", "treeitem") and get(U.UIA_SelectionItemIsSelectedPropertyId):
                out.append("selected")
            if role != "document" and get(U.UIA_HasKeyboardFocusPropertyId):
                out.append("focused")
            if role != "text" and not get(U.UIA_IsEnabledPropertyId):
                out.append("disabled")
            return " ".join(x for x in out if x)

        while True:
            hwnd, box, reply = self._jobs.get()
            if hwnd == "set":
                try:
                    reply.put(put_value(U, auto, *box))
                except Exception as e:
                    reply.put(e if isinstance(e, RuntimeError) else RuntimeError("this control does not take a value directly"))
                continue
            if hwnd == "selected":
                try:
                    part = auto.GetFocusedElement()
                    if part.CurrentIsPassword:
                        raise ValueError
                    part = part.GetCurrentPattern(U.UIA_TextPatternId).QueryInterface(U.IUIAutomationTextPattern).GetSelection()
                    reply.put(" ".join(part.GetElement(i).GetText(400) for i in range(min(part.Length, 3))))
                except Exception:  # most controls have no text to select
                    reply.put("")
                continue
            if hwnd is None:  # name_at
                try:
                    reply.put(auto.ElementFromPoint(U.tagPOINT(int(box[0]), int(box[1]))).CurrentName or "")
                except Exception:
                    reply.put(None)
                continue
            out = []
            try:
                found = auto.ElementFromHandle(hwnd).FindAllBuildCache(U.TreeScope_Subtree, useful, cache)
                for i in range(found.Length):
                    e = found.GetElement(i)
                    role = ROLES.get(e.CachedControlType)
                    if not role or e.CachedIsOffscreen:
                        continue
                    name, r = " ".join((e.CachedName or "").split())[:60], e.CachedBoundingRectangle
                    cx, cy = (r.left + r.right) / 2, (r.top + r.bottom) / 2
                    if r.right - r.left < 3 or r.bottom - r.top < 3 or not (box[0] <= cx < box[2] and box[1] <= cy < box[3]):
                        continue
                    if name or role == "edit":
                        out.append((role, name, r.left, r.top, r.right, r.bottom, state(e, role)))
                if len(out) > MAX_ELEMENTS:  # plain text is in the screenshot already
                    out = [e for e in out if e[0] != "text"]
            except Exception:
                pass  # no readable controls: the screenshot still works
            reply.put(out[:MAX_ELEMENTS])

    def set_value(self, x, y, value):
        """Puts a slider or number at a value without the mouse. Returns what it is now. Raises RuntimeError if it cannot."""
        reply = queue.Queue()
        self._jobs.put(("set", (x, y, value), reply))
        try:
            got = reply.get(timeout=2)
        except queue.Empty:
            raise RuntimeError("this control did not answer")
        if isinstance(got, Exception):
            raise got
        return got

    def name_at(self, x, y):
        """Live name of whatever is under a point now, menus and popups included. None if unreadable."""
        reply = queue.Queue()
        self._jobs.put((None, (x, y), reply))
        try:
            return reply.get(timeout=0.25)
        except queue.Empty:
            return None

    def look(self, wait=0.35, screen=None, windows=()):
        """The screen with the active window, or another one with the window in front there. windows: (hwnd, title), front first."""
        front = hwnd = win32gui.GetForegroundWindow()
        mine, all_ = screen_of(front), screens()
        screen = screen if screen and 1 <= screen <= len(all_) else mine
        mon = all_[screen - 1]
        if screen != mine:
            hwnd = next((h for h, _ in windows if not win32gui.IsIconic(h) and screen_of(h) == screen), None)
        reply = queue.Queue()
        started = time.time()
        if not hwnd:
            reply.put([])
        elif self._jobs.empty():
            self._jobs.put((hwnd, mon, reply))
        chosen = queue.Queue()
        self._jobs.put(("selected", None, chosen)) if hwnd == front and hwnd else chosen.put("")
        img = grab(mon)
        scale = min(1.0, WIDTH / img.width, 1568 / img.height)
        try:
            elements = reply.get(timeout=max(0.01, wait - (time.time() - started)))
        except queue.Empty:
            elements = []
        try:
            selected = " ".join(chosen.get(timeout=max(0.01, wait - (time.time() - started))).split())
        except queue.Empty:
            selected = ""
        return View("", (round(img.width * scale), round(img.height * scale)), mon[:2], scale, win32gui.GetWindowText(hwnd) if hwnd else "", front, elements, img, started, screen, win32api.GetCursorPos(), selected)

    def settle(self, check, longest=0.9):
        """Wait until the screen stops changing, so the next look is not mid-animation."""
        begun, last, still = time.time(), None, 0
        end = begun + longest
        while time.time() < end:
            check()
            hwnd = win32gui.GetForegroundWindow()
            now = thumbnail(win32api.GetMonitorInfo(win32api.MonitorFromWindow(hwnd, 2))["Monitor"])
            if last:
                changed = sum(ImageChops.difference(now, last).histogram()[12:])
                still = still + 1 if changed < 40 else 0
                if still >= 2 and time.time() - begun > 0.08:
                    return
            last = now
            time.sleep(0.015)

    def wait_ready(self, check, longest):
        """A wait that ends early: once something has changed and the screen has then been still for a moment."""
        end, last, changed_at, seen = time.time() + longest, None, time.time(), False
        while time.time() < end:
            check()
            now = thumbnail(win32api.GetMonitorInfo(win32api.MonitorFromWindow(win32gui.GetForegroundWindow(), 2))["Monitor"])
            if last and sum(ImageChops.difference(now, last).histogram()[12:]) >= 40:
                seen, changed_at = True, time.time()
            if seen and time.time() - changed_at > 0.15:
                return
            last = now
            time.sleep(0.02)


_local = threading.local()


def thumbnail(mon, w=160, h=90):
    """A tiny gray copy of the screen, shrunk by Windows itself. Twice as quick as a full grab."""
    dc = win32gui.GetDC(0)
    src = win32ui.CreateDCFromHandle(dc)
    mem, bmp = src.CreateCompatibleDC(), win32ui.CreateBitmap()
    try:
        bmp.CreateCompatibleBitmap(src, w, h)
        mem.SelectObject(bmp)
        win32gui.SetStretchBltMode(mem.GetSafeHdc(), 4)
        mem.StretchBlt((0, 0), (w, h), src, (mon[0], mon[1]), (mon[2] - mon[0], mon[3] - mon[1]), win32con.SRCCOPY)
        return without_us(Image.frombuffer("RGB", (w, h), bmp.GetBitmapBits(True), "raw", "BGRX", 0, 1).convert("L"), mon)
    finally:
        mem.DeleteDC()
        win32gui.DeleteObject(bmp.GetHandle())
        win32gui.ReleaseDC(0, dc)


def grab(mon):
    if not hasattr(_local, "mss"):
        _local.mss = mss.MSS()
    g = _local.mss.grab({"left": mon[0], "top": mon[1], "width": mon[2] - mon[0], "height": mon[3] - mon[1]})
    return without_us(Image.frombytes("RGB", g.size, g.bgra, "raw", "BGRX"), mon, "shape")
