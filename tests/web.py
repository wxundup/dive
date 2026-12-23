"""Real web pages in a hidden window of this process: nothing on the user's screen, mouse, keyboard, clipboard or browser is touched."""
import ctypes, os, sys, time
os.environ.setdefault("QTWEBENGINE_CHROMIUM_FLAGS", "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --mute-audio")
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import numpy as np
from PySide6.QtCore import QEvent, QEventLoop, QPointF, Qt, QTimer, QUrl
from PySide6.QtGui import QImage, QKeyEvent, QMouseEvent
from PySide6.QtWebEngineCore import QWebEngineProfile
from PySide6.QtWebEngineWidgets import QWebEngineView
from PySide6.QtWidgets import QApplication
qt = QApplication.instance() or QApplication([])
KEY = dict(left=Qt.Key_Left, right=Qt.Key_Right, up=Qt.Key_Up, down=Qt.Key_Down, space=Qt.Key_Space, escape=Qt.Key_Escape, delete=Qt.Key_Delete)
def spin(ms): l = QEventLoop(); QTimer.singleShot(int(ms), l.quit); l.exec()

class Page:
    def __init__(self, url, w=1280, h=900):
        self.v = QWebEngineView(); self.v.setAttribute(Qt.WA_DontShowOnScreen); self.v.resize(w, h); self.v.show(); self.v.load(QUrl(url)); self.w, self.h = w, h; self.down = set()
    def js(self, code):
        out, l = [], QEventLoop(); self.v.page().runJavaScript(code, lambda v: (out.append(v), l.quit())); QTimer.singleShot(4000, l.quit); l.exec(); return out[0] if out else None
    def picture(self):
        im = self.v.grab().toImage().convertToFormat(QImage.Format_RGB888)
        return np.frombuffer(im.constBits(), np.uint8).reshape(im.height(), im.bytesPerLine())[:, :im.width() * 3].reshape(im.height(), im.width(), 3).copy()
    def to(self): return self.v.focusProxy() or self.v
    def key(self, k, down): qt.sendEvent(self.to(), QKeyEvent(QEvent.KeyPress if down else QEvent.KeyRelease, KEY.get(k) or ord(k.upper()), Qt.NoModifier, "" if k in KEY else k))
    def mouse(self, kind, x, y, held=False): p = QPointF(x, y); qt.sendEvent(self.to(), QMouseEvent(kind, p, self.to().mapToGlobal(p), Qt.NoButton if kind == QEvent.MouseMove else Qt.LeftButton, Qt.LeftButton if held else Qt.NoButton, Qt.NoModifier))
    def click(self, x, y): self.mouse(QEvent.MouseMove, x, y); self.mouse(QEvent.MouseButtonPress, x, y, True); self.mouse(QEvent.MouseButtonRelease, x, y)
