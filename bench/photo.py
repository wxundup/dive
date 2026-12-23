"""photo.py page.html out.png width height [ms]: renders a local page off-screen and saves a picture."""
import os, sys
os.environ.setdefault("QTWEBENGINE_CHROMIUM_FLAGS", "--disable-features=CalculateNativeWinOcclusion")
from PySide6.QtCore import Qt, QTimer, QUrl
from PySide6.QtWidgets import QApplication
from PySide6.QtWebEngineWidgets import QWebEngineView
qt = QApplication([]); v = QWebEngineView(); v.setAttribute(Qt.WA_ShowWithoutActivating); v.setWindowFlags(Qt.Tool | Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus)
if "clear" in sys.argv: v.setAttribute(Qt.WA_TranslucentBackground); v.page().setBackgroundColor(Qt.transparent)
v.resize(int(sys.argv[3]), int(sys.argv[4])); v.move(-9000, 50); v.load(QUrl.fromLocalFile(os.path.abspath(sys.argv[1]))); v.show()
QTimer.singleShot(int(sys.argv[5]) if len(sys.argv) > 5 else 3000, lambda: (v.grab().save(sys.argv[2]), os._exit(0)))
qt.exec()
