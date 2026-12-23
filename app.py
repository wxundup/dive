"""Dive: say "Hey Dive" and what you want."""
import argparse, base64, ctypes, json, math, os, sys, threading, time
from ctypes.wintypes import HWND, POINT, RECT

os.environ.setdefault("QTWEBENGINE_CHROMIUM_FLAGS", "--enable-gpu-rasterization --disable-features=CalculateNativeWinOcclusion")
from PySide6.QtCore import QEvent, QObject, QRect, Qt, QTimer, QUrl, Signal, Slot
from PySide6.QtGui import QAction, QGuiApplication, QIcon, QImage, QPixmap
from PySide6.QtWebChannel import QWebChannel
from PySide6.QtWebEngineCore import QWebEnginePage, QWebEngineSettings
from PySide6.QtWebEngineWidgets import QWebEngineView
from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

import cues
import screen
from core import HERE, Core
from cues import Cues

user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
user32.GetWindowLongPtrW.restype = ctypes.c_ssize_t
user32.GetForegroundWindow.restype = ctypes.c_ssize_t


class Bridge(QObject):
    """The only thing the page can reach."""
    event = Signal(str)
    called = Signal(str, str)

    @Slot(str, str)
    def call(self, name, value):
        self.called.emit(name, value)


class LocalPage(QWebEnginePage):
    def acceptNavigationRequest(self, url, kind, main):
        return url.isLocalFile()

    def javaScriptConsoleMessage(self, level, message, line, source):
        if sys.stderr:
            print(f"{os.path.basename(source)}:{line} {message}", file=sys.stderr)


class Shape(QWebEngineView):
    """Dive on screen: one small shape at the top edge that stretches into whatever is needed.
    The window is larger than the shape: as tall as the screen has room for, so nothing in it needs to scroll.
    Only the character, the bar and a little around them take the mouse, and only while no task is using it."""
    SIZE = (760, 1100)  # at most
    ENTER, LEAVE = 8, 12  # how near the mouse has to come, and how far it has to go, so that no edge can flicker
    WHOLE = 710  # so tall the page has to be for all settings to show at once. On a lower screen it is drawn smaller
    GRACE = .2  # seconds it stays open after the mouse went off it
    THROUGH, NO_FOCUS = 0x20, 0x08000000  # WS_EX_TRANSPARENT, WS_EX_NOACTIVATE

    def __init__(self, bridge):
        super().__init__()
        self.setPage(LocalPage(self))
        self.page().setBackgroundColor(Qt.transparent)
        self.setContextMenuPolicy(Qt.NoContextMenu)
        self.setWindowFlags(Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool | Qt.NoDropShadowWindowHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setWindowTitle("Dive")
        self.bridge, self.phase, self.mark, self.running = bridge, "starting", True, False
        self.box, self.over, self.panel, self.style, self.back, self.cursor = [], False, False, None, None, None  # box: the character, and the bar when there is one
        self.channel = QWebChannel(self)
        self.channel.registerObject("bridge", bridge)
        self.page().setWebChannel(self.channel)
        self.load(QUrl.fromLocalFile(os.path.join(HERE, "ui", "index.html")))
        self.hider = QTimer(self, singleShot=True, interval=700, timeout=self.hide)
        self.mouse = QTimer(self, interval=40, timeout=self.touch)
        self.ticks, self.left = 0, 0.0  # left: when the mouse went off it
        self.at = None

    def tell(self, **m):
        self.bridge.event.emit(json.dumps(m))

    def place(self):
        """Top centre of the screen being worked on. It moves over only between tasks, never while it is showing something."""
        front = user32.GetForegroundWindow()
        if self.at is None or (front and front != int(self.winId())):
            corner = screen.screens()[screen.screen_of(front) - 1][:2] if front else (0, 0)
            self.at = next((s for s in QGuiApplication.screens() if s.geometry().topLeft().toTuple() == corner), QGuiApplication.primaryScreen())
        area = (self.at if self.at in QGuiApplication.screens() else QGuiApplication.primaryScreen()).availableGeometry()
        w, h = min(self.SIZE[0], area.width()), min(self.SIZE[1], area.height())
        spot = QRect(area.center().x() - w // 2, area.top(), w, h)
        if spot != self.geometry():
            self.setGeometry(spot)
            self.style = None
        self.setZoomFactor(max(.75, min(1.0, h / self.WHOLE)))

    def appear(self):
        self.hider.stop()
        if not self.isVisible():
            self.place()
            self.show()
            self.style = None
            self.touch()
            self.mouse.start()

    def follow(self, m):
        if self.phase == "idle" and m["phase"] != "idle" and not self.panel:
            self.place()
        self.phase, self.mark, self.running = m["phase"], m.get("idleMark", True), m["running"]
        self.settle()

    def settle(self):
        if not self.panel and (self.phase == "idle" and not self.mark or self.phase in ("idle", "research") and game_in_front()):
            if self.isVisible() and not self.hider.isActive():
                self.hider.start()
        else:
            self.appear()
            if self.phase == "idle" and not self.panel:
                self.place()

    def hideEvent(self, e):
        self.mouse.stop()
        screen.own["shape"] = None
        super().hideEvent(e)

    def near(self, x, y, far):
        """Whether a spot in the window is on the character or the bar, or at most this far from one of them. Both have round corners."""
        for left, top, w, h in self.box:
            c = min(24 if w > h else 12, w / 2, h / 2)  # the character is narrow: with corners that round there was little of it left at the edge of the screen
            if math.hypot(max(abs(x - left - w / 2) - w / 2 + c, 0), max(abs(y - top - h / 2) - h / 2 + c, 0)) <= c + far:
                return True
        return False

    def frame(self, side=LEAVE, low=LEAVE):
        """Where the character and the bar are on the screen now, in pixels, with the room around them that counts as Dive."""
        r, at = self.devicePixelRatioF(), RECT()
        if not self.box or not user32.GetWindowRect(HWND(int(self.winId())), ctypes.byref(at)):
            return None
        return (at.left + (min(b[0] for b in self.box) - side) * r, at.top,
                at.left + (max(b[0] + b[2] for b in self.box) + side) * r, at.top + (max(b[1] + b[3] for b in self.box) + low) * r)

    def touch(self):
        """Lets the mouse through everywhere but on the character and the bar. While a task runs it is let through there too.
        The character counts in every view: when only the bar did, opening it left a mouse on the character outside, which closed it again."""
        spot = POINT()
        user32.GetCursorPos(ctypes.byref(spot))
        self.ticks += 1
        if self.ticks % 25 == 0:
            self.settle()
        if self.style is None or self.left or (spot.x, spot.y) != self.cursor or self.ticks % 5 == 0:
            self.cursor = (spot.x, spot.y)
            r, at = self.devicePixelRatioF(), RECT()
            user32.GetWindowRect(HWND(int(self.winId())), ctypes.byref(at))
            x, y = (spot.x - at.left) / r, (spot.y - at.top) / r
            wide = max([b[2] for b in self.box], default=0)
            screen.own["shape"] = self.frame(max(260 - wide, 0) / 2 + 24, 34)  # room for the shadow and the shape on its way to a new size
            open_to_mouse = self.panel or self.phase == "asking" or not self.running
            over = open_to_mouse and self.near(x, y, self.LEAVE if self.over else self.ENTER)
            hit = over
            if hit or not open_to_mouse or not self.over:
                self.left = 0.0
            else:  # a hand is not steady: it stays open for a moment, though clicks go through at once
                self.left = self.left or time.monotonic()
                over = time.monotonic() - self.left < self.GRACE
                self.left = self.left if over else 0.0
            if over != self.over:
                self.over = over
                self.tell(type="hover", on=over)
            style = (0 if hit else self.THROUGH) | (0 if self.panel else self.NO_FOCUS)
            if style != self.style:
                self.style = style
                h = HWND(int(self.winId()))
                user32.SetWindowLongPtrW(h, -20, ctypes.c_ssize_t((user32.GetWindowLongPtrW(h, -20) & ~(self.THROUGH | self.NO_FOCUS)) | style | 0x80000))

    def open(self):
        """Opens the panel with the keyboard in it, and remembers which window to go back to."""
        self.appear()
        if not self.panel:
            self.place()
            front = user32.GetForegroundWindow()
            self.back = front if front and front != int(self.winId()) else None
        self.panel, self.style = True, None
        self.touch()
        self.raise_()
        self.activateWindow()
        user32.SetForegroundWindow(HWND(int(self.winId())))
        self.setFocus()
        self.tell(type="open")

    def shut(self):
        """The page closed the panel: the window that was in front gets the keyboard back."""
        if self.panel:
            self.panel, self.style = False, None
            if self.back and user32.GetForegroundWindow() == int(self.winId()):
                user32.SetForegroundWindow(HWND(self.back))
            self.touch()
            self.settle()

    def changeEvent(self, e):
        if e.type() == QEvent.ActivationChange and self.panel and not self.isActiveWindow():
            QTimer.singleShot(0, lambda: self.panel and not self.isActiveWindow() and self.tell(type="close"))
        super().changeEvent(e)


def game_in_front():
    """Whether another program covers the whole screen it is on, such as a game or a film."""
    h, at = user32.GetForegroundWindow(), RECT()
    name = ctypes.create_unicode_buffer(32)
    user32.GetClassNameW(HWND(h), name, 32)
    if not h or name.value in ("Progman", "WorkerW", "XamlExplorerHostIslandWindow"):
        return False
    user32.GetWindowRect(HWND(h), ctypes.byref(at))
    full = screen.screens()[screen.screen_of(h) - 1]
    return at.left <= full[0] and at.top <= full[1] and at.right >= full[2] and at.bottom >= full[3] and not user32.IsZoomed(HWND(h))


def app_icon(awake=True):
    """The character itself, photographed from the page by bench/icon.py. Eyes shut when Dive is not listening."""
    return QIcon(os.path.join(HERE, "ui", "pip.png" if awake else "pip-asleep.png"))


class App(QObject):
    out = Signal(dict)
    cue = Signal(dict)

    def __init__(self, qt, folder=HERE, listen=True):
        super().__init__()
        self.qt, self.core, self.folder, self.listen = qt, None, folder, listen
        self.bridge = Bridge()
        self.bridge.called.connect(self.on_call)
        self.shape, self.cues = Shape(self.bridge), Cues()
        self.out.connect(self.deliver)
        self.cue.connect(self.on_cue)
        self.cues.glass.emptied.connect(lambda: self.core and self.core.ink(False))
        self.icon, self.asleep_icon = app_icon(), app_icon(False)
        qt.setWindowIcon(self.icon)
        self.tray, self.menu = QSystemTrayIcon(self.icon), QMenu()
        self.listen_action = QAction("Stop listening", self.menu, triggered=lambda: self.core and self.core.listen(not self.core.listening))
        self.menu.addAction(QAction("Open Dive", self.menu, triggered=self.shape.open))
        self.menu.addAction(self.listen_action)
        self.menu.addSeparator()
        self.menu.addAction(QAction("Quit", self.menu, triggered=self.quit))
        self.tray.setContextMenu(self.menu)
        self.tray.setToolTip("Dive")
        self.tray.activated.connect(lambda why: why == QSystemTrayIcon.Trigger and self.shape.open())
        self.tray.show()
        threading.Thread(target=self.load, daemon=True).start()  # the shape appears at once, the speech model loads behind it

    def on_cue(self, m):
        if m["k"] != "away":
            return self.cues.show(m)
        # a click: on Dive itself or on a drawing it changes nothing, beside them it puts them away. On another screen they can stay.
        x, y, core = m["x"], m["y"], self.core
        shape, at = self.shape.frame(), screen.at(x, y)
        if not core or shape and shape[0] <= x <= shape[2] and shape[1] <= y <= shape[3]:
            return
        if core.kept and self.shape.isVisible() and shape and screen.at(shape[0] + 1, shape[1] + 1) == at:
            core.dismiss()
        if self.cues.glass.beside(x, y, at):
            core.wipe()

    def load(self):
        try:
            self.core = Core(self.out.emit, self.cue.emit, self.folder, self.listen)
            for e in self.core.snapshot():
                self.out.emit(e)
        except Exception as e:
            self.out.emit({"type": "state", "phase": "error", "text": str(e)[:300], "hint": "", "running": False})

    def deliver(self, m):
        if m["type"] == "state":
            self.shape.follow(m)
        elif m["type"] == "listening":
            self.listen_action.setText("Stop listening" if m["on"] else "Start listening")
            self.tray.setIcon(self.icon if m["on"] or (self.core and self.core.cfg["mode"] == "key") else self.asleep_icon)
            self.listen_action.setEnabled(not self.core or self.core.cfg["mode"] != "key")
        self.bridge.event.emit(json.dumps(m, ensure_ascii=False))

    def on_call(self, name, value):
        value, core = json.loads(value), self.core
        if name == "shape":
            z = self.shape.zoomFactor()
            self.shape.box, self.shape.cursor = [[v * z for v in b] for b in value], None
        elif name == "open":
            self.shape.open()
        elif name == "panel":
            None if value else self.shape.shut()
        elif name == "look":  # the character was changed, or has just been drawn for the first time
            cues.paint(value["accent"])
            self.icon, self.asleep_icon = (QIcon(QPixmap.fromImage(QImage.fromData(base64.b64decode(value[k].split(",", 1)[1])))) for k in ("awake", "asleep"))
            self.tray.setIcon(self.icon if not core or core.listening or core.cfg["mode"] == "key" else self.asleep_icon)
        if not core:
            return
        if name == "ready":
            for e in core.snapshot():
                self.deliver(e)
        elif name == "run":  # typed commands are about the window behind the panel, so it comes back to the front first
            self.shape.shut()
            QTimer.singleShot(120, lambda: core.submit(value))
        elif name in ("stop", "clear", "wipe", "dismiss", "sign_in", "cancel_sign_in", "sign_out", "remove_key", "stop_research", "end_teaching"):
            getattr(core, "clear_history" if name == "clear" else name)()
        elif name in ("answer", "listen", "set", "forget", "save_key", "browse", "new_wake", "drop_wake", "teach", "open_report"):
            getattr(core, name)(value)
        elif name in ("background", "stop_job", "open_job", "forget_fact", "forget_all") and callable(getattr(core, name, None)):
            getattr(core, name)(*([] if name == "forget_all" else [value]))

    def quit(self):
        self.tray.hide()
        if self.core:
            self.core.close()
        os._exit(0)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--do", metavar="COMMAND", help="run one typed command and exit")
    ap.add_argument("--hidden", action="store_true", help="start without opening the panel")
    args = ap.parse_args()
    if args.do:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
        letters = QGuiApplication([])  # drawings measure their words with it
        done = threading.Event()
        core = Core(lambda m: (print(m["step"]["t"], m["step"]["text"]) if m["type"] == "step" else print(m["tasks"][0]["result"]) or done.set() if m["type"] == "history" and m["tasks"]
                             else print(m["text"]) or core.quiet.live() or core.quiet.watches or done.set() if m["type"] == "state" and m["phase"] == "say" and not m["running"] else None), listen=False)
        core.confirm = core.agent.confirm = lambda reason, code="", **more: input(f"{reason}. {code}\nAllow? [y/N] ").strip().lower() == "y"
        core.submit(args.do)
        done.wait()
        core.close()
        os._exit(0)
    kernel32.CreateMutexW(None, False, "DiveVoiceControl")
    running = kernel32.GetLastError() == 183
    wake = kernel32.CreateEventW(None, False, False, "DiveShowWindow")
    if running:  # a second start just opens the panel of the first
        kernel32.SetEvent(wake)
        return
    ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("Dive.VoiceControl")
    qt = QApplication(sys.argv[:1])
    qt.setQuitOnLastWindowClosed(False)
    app = App(qt)
    if not args.hidden:
        app.shape.open()
    poll = QTimer(interval=250, timeout=lambda: kernel32.WaitForSingleObject(wake, 0) == 0 and app.shape.open())
    poll.start()
    qt.exec()


if __name__ == "__main__":
    main()
