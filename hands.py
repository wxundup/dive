"""Mouse, keyboard, windows and app launching. Nothing here decides anything."""
import ctypes, difflib, json, math, os, re, subprocess, threading, time, urllib.parse, winreg
from contextlib import contextmanager
from ctypes import wintypes as w

import win32api, win32con, win32gui, win32process

u32 = ctypes.windll.user32


class Stopped(Exception):
    """The user pressed Escape, said stop, or took the mouse."""


class _MI(ctypes.Structure):
    _fields_ = [("dx", w.LONG), ("dy", w.LONG), ("data", w.DWORD), ("flags", w.DWORD), ("time", w.DWORD), ("extra", ctypes.c_size_t)]


class _KI(ctypes.Structure):
    _fields_ = [("vk", w.WORD), ("scan", w.WORD), ("flags", w.DWORD), ("time", w.DWORD), ("extra", ctypes.c_size_t)]


class _U(ctypes.Union):
    _fields_ = [("mi", _MI), ("ki", _KI)]


class _IN(ctypes.Structure):
    _fields_ = [("type", w.DWORD), ("u", _U)]


KEYS = {
    "enter": 0x0D, "return": 0x0D, "tab": 0x09, "esc": 0x1B, "escape": 0x1B, "space": 0x20, "backspace": 0x08,
    "delete": 0x2E, "del": 0x2E, "insert": 0x2D, "home": 0x24, "end": 0x23, "pageup": 0x21, "pagedown": 0x22,
    "up": 0x26, "down": 0x28, "left": 0x25, "right": 0x27, "ctrl": 0x11, "control": 0x11, "shift": 0x10,
    "alt": 0x12, "win": 0x5B, "windows": 0x5B, "printscreen": 0x2C, "menu": 0x5D,
    "playpause": 0xB3, "nexttrack": 0xB0, "prevtrack": 0xB1, "mute": 0xAD, "volumedown": 0xAE, "volumeup": 0xAF,
    "plus": 0xBB, "minus": 0xBD, **{f"f{i}": 0x6F + i for i in range(1, 13)},
}
EXTENDED = {0x2E, 0x2D, 0x24, 0x23, 0x21, 0x22, 0x26, 0x28, 0x25, 0x27, 0x5B, 0x5D}


PLAIN = re.compile(r"app|desktop|studio|launcher|player|browser|client|beta|preview|for|windows|new|classic|x64|64-bit|[\d.]+")  # words in an app's name that nobody says


def parse_keys(combo):
    """'ctrl+shift+t' -> virtual key codes. Raises ValueError on an unknown name."""
    combo = combo.lower().strip()
    parts = combo[:-1].rstrip("+").split("+") + ["+"] if combo.endswith("+") else combo.split("+")
    out = []
    for name in (p.strip().replace(" ", "").replace("_", "") for p in parts if p):
        if name in KEYS:
            out.append(KEYS[name])
        elif len(name) == 1:
            code = u32.VkKeyScanW(ctypes.c_wchar(name))
            if code == -1:
                raise ValueError(f"unknown key {name}")
            if (code >> 8) & 1 and 0x10 not in out:
                out.append(0x10)
            out.append(code & 0xFF)
        else:
            raise ValueError(f"unknown key {name}")
    if not out:
        raise ValueError("no key given")
    return out


class Hands:
    def __init__(self):
        self.stop = threading.Event()
        self.held_until = 0.0  # paused while the user is talking to us
        self.own_escape = 0.0  # when we last pressed Escape ourselves
        self.expected = None  # where we left the cursor
        self.apps = {}
        threading.Thread(target=self._load_apps, daemon=True).start()

    # --- safety -----------------------------------------------------------
    def wait_while_held(self):
        while time.time() < self.held_until and not self.stop.is_set():
            time.sleep(0.01)

    def begin(self):
        self.stop.clear()
        self.expected = win32api.GetCursorPos()

    def check(self):
        self.wait_while_held()
        if self.expected and not self.stop.is_set():
            x, y = win32api.GetCursorPos()
            if abs(x - self.expected[0]) + abs(y - self.expected[1]) > 40:
                self._give_way()
        if self.stop.is_set():
            raise Stopped()

    TAKES_OVER = 1.5  # seconds of moving the mouse that mean they want it back

    def _give_way(self):
        """They moved the mouse. A bump, or a hand that settles on it, only holds things up for a moment. A click or going on moving means they take over."""
        begun = rested = time.time()
        at = win32api.GetCursorPos()
        while not self.stop.is_set():
            now = win32api.GetCursorPos()
            if any(u32.GetAsyncKeyState(b) & 0x8000 for b in (1, 2)) or time.time() - begun > self.TAKES_OVER:
                self.stop.set()
            elif now != at:
                at, rested = now, time.time()
            elif time.time() - rested > .3:
                self.expected = at
                return
            time.sleep(0.01)

    def pause(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            self.check()
            time.sleep(0.01)

    # --- input ------------------------------------------------------------
    def _send(self, items):
        arr = (_IN * len(items))(*items)
        if u32.SendInput(len(items), arr, ctypes.sizeof(_IN)) != len(items):
            raise RuntimeError("Windows blocked the input")

    def _key(self, vk, up=False):
        return _IN(1, _U(ki=_KI(vk, u32.MapVirtualKeyW(vk, 0), (2 if up else 0) | (1 if vk in EXTENDED else 0), 0, 0)))

    def keys(self, combo):
        self.check()
        codes = parse_keys(combo)
        if 0x1B in codes:
            self.own_escape = time.time()
        self._send([self._key(c) for c in codes] + [self._key(c, True) for c in reversed(codes)])

    def type(self, text):
        for start in range(0, len(text), 40):
            self.check()
            items = []
            for ch in text[start:start + 40]:
                if ch in "\n\t":
                    vk = 0x0D if ch == "\n" else 0x09
                    items += [self._key(vk), self._key(vk, True)]
                    continue
                raw = ch.encode("utf-16-le")
                for i in range(0, len(raw), 2):
                    unit = int.from_bytes(raw[i:i + 2], "little")
                    items += [_IN(1, _U(ki=_KI(0, unit, 4, 0, 0))), _IN(1, _U(ki=_KI(0, unit, 6, 0, 0)))]
            if items:
                self._send(items)
            time.sleep(0.004)

    def move(self, x, y):
        self.check()
        win32api.SetCursorPos((int(x), int(y)))
        self.expected = win32api.GetCursorPos()

    def _mouse(self, flags, data=0):
        self._send([_IN(0, _U(mi=_MI(0, 0, data & 0xFFFFFFFF, flags, 0, 0)))])

    def glide(self, x, y):
        """Moves like a real mouse. Apps that follow a drag need these events; setting the cursor does not always send them."""
        self.check()
        l, t, wide, tall = (u32.GetSystemMetrics(n) for n in (76, 77, 78, 79))
        self._send([_IN(0, _U(mi=_MI(int((x - l) * 65536 / wide) + 1, int((y - t) * 65536 / tall) + 1, 0, 0x0001 | 0x4000 | 0x8000, 0, 0)))])
        self.expected = (int(x), int(y))

    @contextmanager
    def holding(self, combo):
        """Keys such as ctrl or shift stay down meanwhile, and always come up again."""
        codes = parse_keys(combo) if combo else []
        try:
            if codes:
                self._send([self._key(c) for c in codes])
            yield
        finally:
            if codes:
                self._send([self._key(c, True) for c in reversed(codes)])

    def click(self, x, y, button="left", count=1, hold=None):
        self.move(x, y)
        time.sleep(0.004)  # lets hover state register before the press
        down, up = {"left": (2, 4), "right": (8, 16), "middle": (32, 64)}.get(button, (2, 4))
        with self.holding(hold):
            for _ in range(max(1, min(int(count), 3))):
                self._mouse(down)
                self._mouse(up)

    def press(self, combo, times=1, ms=0):
        """A key several times, or held down for a while."""
        for _ in range(max(1, min(int(times), 200))):
            if ms:
                self.check()
                with self.holding(combo):
                    self.pause(min(float(ms), 10000) / 1000)
            else:
                self.keys(combo)
            if times > 1:
                time.sleep(0.012)

    def drag(self, points, button="left", hold=None):
        """Two points: pick up, carry, drop. More points: one stroke through all of them, for drawing."""
        down, up = {"left": (2, 4), "right": (8, 16), "middle": (32, 64)}.get(button, (2, 4))
        drop, (x, y) = len(points) == 2, points[0]
        self.move(x, y)
        self.pause(0.05)
        with self.holding(hold):
            self._mouse(down)
            try:
                self.pause(0.09 if drop else 0.02)  # lists only let go of an item after a moment
                for x2, y2 in points[1:]:
                    far = math.hypot(x2 - x, y2 - y)
                    n = max(2, min(60, round(far / 14)) if drop else round(far / 10))
                    for i in range(1, n + 1):
                        k = i / n
                        k = k * k * (3 - 2 * k) if drop else k
                        self.glide(x + (x2 - x) * k, y + (y2 - y) * k)
                        time.sleep(0.008 if drop else 0.004)
                    x, y = x2, y2
                self.pause(0.13 if drop else 0.02)  # the place to drop has to notice it first
            except Stopped:
                if drop:  # Escape calls a drag off, so nothing lands halfway
                    self.own_escape = time.time()
                    self._send([self._key(0x1B), self._key(0x1B, True)])
                raise
            finally:
                self._mouse(up)

    def scroll(self, x, y, amount):
        self.move(x, y)
        self._mouse(0x0800, int(max(-30, min(30, amount)) * 120))

    # --- windows and apps -------------------------------------------------
    def _load_apps(self):
        try:
            out = subprocess.run(
                ["powershell", "-NoProfile", "-Command",
                 "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ConvertTo-Json -Compress"],
                capture_output=True, encoding="utf-8", timeout=30, creationflags=0x08000000).stdout
            self.apps = {a["Name"].lower(): a["AppID"] for a in json.loads(out) if a.get("Name")}
        except Exception as e:
            print("could not list installed apps:", e)

    def find_app(self, name, strict=False):
        """The installed app they mean, or None. "YouTube" is not "YouTube Playlist Downloader", but "Chrome" is "Google Chrome"."""
        name = name.lower().strip(" .")
        if name in self.apps:
            return name
        full = [a for a in self.apps if a.startswith(name + " ") and all(PLAIN.fullmatch(w) for w in a[len(name) + 1:].split())]
        full = full or [a for a in self.apps if a.endswith(" " + name) and "uninstall" not in a and len(a.split()) - len(name.split()) == 1]
        if len(full) == 1:
            return full[0]
        close = [] if strict else difflib.get_close_matches(name, self.apps, 1, 0.8)
        return close[0] if close else None

    def near(self, name):
        """Installed apps with a similar name, for the model to choose from."""
        name = name.lower().strip(" .")
        return (sorted((a for a in self.apps if name in a and "uninstall" not in a), key=len) + difflib.get_close_matches(name, self.apps, 3, 0.5))[:4]

    def open_app(self, name):
        self.check()
        hwnd = self.find_window(name)
        if hwnd:
            self.focus(hwnd)
            return True  # it may hold the user's work, so the caller should look before typing
        app = self.find_app(name)
        if not app:
            near = self.near(name)
            raise RuntimeError(f"no installed app called {name}. If a website by that name exists, open it with url."
                               + (f" Installed apps with a similar name: {', '.join(near)}. Open one of those only if it is what they meant" if near else ""))
        os.startfile("shell:AppsFolder\\" + self.apps[app])

    def open_url(self, url):
        self.check()
        if "://" not in url:
            url = "https://" + url
        if not url.lower().startswith(("https://", "http://")):
            raise RuntimeError("only web addresses can be opened")
        os.startfile(url)

    def show_file(self, path):
        """Opens a page that Dive made, in the browser. Whatever else is set up to open such files, an editor for example, is passed over."""
        exe = browser()
        if exe:
            subprocess.Popen([exe, "file:///" + urllib.parse.quote(os.path.abspath(path).replace("\\", "/"), safe="/:")], creationflags=0x08000000)
        else:
            os.startfile(path)

    def windows(self):
        found = []

        def each(h, _):
            if not win32gui.IsWindowVisible(h) or not win32gui.GetWindowText(h) or win32gui.GetWindow(h, 4):
                return
            if win32gui.GetWindowLong(h, -20) & 0x80:  # tool windows, including our own bar
                return
            cloaked = w.DWORD()
            ctypes.windll.dwmapi.DwmGetWindowAttribute(w.HWND(h), 14, ctypes.byref(cloaked), 4)
            if not cloaked.value and win32gui.GetClassName(h) != "Progman":
                found.append((h, win32gui.GetWindowText(h)))

        win32gui.EnumWindows(each, None)
        return found

    def find_window(self, title):
        t = title.lower().strip()
        for h, name in self.windows():
            n = name.lower()
            if n == t or n.endswith("- " + t) or n.startswith(t + " ") or process_name(h) == t:
                return h

    def to_screen(self, hwnd, box):
        """Moves a window to the screen with this work area. It keeps its size where that fits, and stays maximized if it was."""
        self.check()
        full = win32gui.GetWindowPlacement(hwnd)[1] == win32con.SW_SHOWMAXIMIZED
        if full or win32gui.IsIconic(hwnd):
            win32gui.ShowWindow(hwnd, win32con.SW_RESTORE)
        l, t, r, b = win32gui.GetWindowRect(hwnd)
        wide, tall = min(r - l, box[2] - box[0]), min(b - t, box[3] - box[1])
        for _ in range(2):  # the second time corrects apps that resize themselves when the scaling changes
            win32gui.SetWindowPos(hwnd, 0, box[0] + (box[2] - box[0] - wide) // 2, box[1] + (box[3] - box[1] - tall) // 2, wide, tall, 0x0014)
        if full:
            win32gui.ShowWindow(hwnd, win32con.SW_MAXIMIZE)
        self.focus(hwnd)

    def focus(self, hwnd):
        self.check()
        if win32gui.IsIconic(hwnd):
            win32gui.ShowWindow(hwnd, win32con.SW_RESTORE)
        # Windows only lets the foreground thread hand focus over, so join it briefly.
        mine, other = ctypes.windll.kernel32.GetCurrentThreadId(), u32.GetWindowThreadProcessId(win32gui.GetForegroundWindow(), None)
        u32.AttachThreadInput(mine, other, True)
        try:
            u32.BringWindowToTop(w.HWND(hwnd))
            u32.SetForegroundWindow(w.HWND(hwnd))
        finally:
            u32.AttachThreadInput(mine, other, False)


def browser():
    """The program that opens web addresses, or None."""
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice") as k:
            kind = winreg.QueryValueEx(k, "ProgId")[0]
        line = winreg.QueryValue(winreg.HKEY_CLASSES_ROOT, kind + r"\shell\open\command")
        exe = line.split('"')[1] if line.startswith('"') else line.split(" ")[0]
        return exe if os.path.exists(exe) else None
    except OSError:
        return None


def process_name(hwnd):
    """'discord' for discord.exe. Empty when Windows will not say."""
    try:
        pid = win32process.GetWindowThreadProcessId(hwnd)[1]
        h = win32api.OpenProcess(0x1000, False, pid)
        try:
            return os.path.splitext(os.path.basename(win32process.GetModuleFileNameEx(h, 0)))[0].lower()
        finally:
            win32api.CloseHandle(h)
    except Exception:
        return ""


def is_elevated(hwnd):
    """True when the window runs as administrator and we do not, so input would be dropped."""
    if ctypes.windll.shell32.IsUserAnAdmin():
        return False
    import win32security
    try:
        pid = win32process.GetWindowThreadProcessId(hwnd)[1]
        h = win32api.OpenProcess(0x1000, False, pid)
        token = win32security.OpenProcessToken(h, win32con.TOKEN_QUERY)
        return bool(win32security.GetTokenInformation(token, win32security.TokenElevation))
    except Exception as e:
        return getattr(e, "winerror", 0) == 5
