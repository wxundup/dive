"""A practice window for measuring and comparing: invisible, lets every click through, never takes the focus. desk_host.py qt|web NUMBER prints its handle, then stays until stdin closes."""
import sys, threading
from PySide6.QtCore import Qt, QTimer
from PySide6.QtWidgets import QApplication, QCheckBox, QComboBox, QGridLayout, QLabel, QLineEdit, QPushButton, QRadioButton, QSlider, QWidget
kind, many = sys.argv[1], int(sys.argv[2])
qt = QApplication(["host"])
w = QWidget(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus | Qt.WindowTransparentForInput | Qt.WindowStaysOnBottomHint)
w.setAttribute(Qt.WA_ShowWithoutActivating); w.setWindowOpacity(0.0); w.setWindowTitle(f"Dive practice {kind} {many}"); w.setGeometry(100, 100, 1000, 800)
grid = QGridLayout(w); grid.setSpacing(0); grid.setContentsMargins(0, 0, 0, 0)
if kind == "web":
    from PySide6.QtWebEngineWidgets import QWebEngineView
    v = QWebEngineView(); grid.addWidget(v)
    rows = "".join([f"<button>Knopf {i} ä</button>", f"<a href='#'>link {i}</a>", f"<input aria-label='field {i}' value='text \"{i}\"'>", f"<input type=checkbox aria-label='box {i}' {'checked' if i % 3 else ''}>", f"<span>plain {i}</span>"][i % 5] for i in range(many))
    v.setHtml(f"<title>x</title><style>*{{font:9px sans-serif;padding:0;margin:0}}input{{width:50px}}</style>{rows}<div style='margin-top:3000px'><button>far below</button></div>")
else:
    for i in range(many):
        n = i % 7
        c = [lambda: QPushButton(f"Knopf {i} ä"), lambda: QLabel(f"plain\u00a0 {i}"), lambda: QLineEdit(f"it's \"{i}\""), lambda: QCheckBox(f"box {i}"), lambda: QRadioButton(f"radio {i}"), lambda: QSlider(Qt.Horizontal), lambda: QComboBox()][n]()
        if n == 3: c.setChecked(bool(i % 2))
        if n == 5: c.setAccessibleName(f"slider {i}"); c.setRange(0, 200); c.setValue(i % 200)
        if n == 6: c.addItems([f"one {i}", f"two {i}"]); c.setAccessibleName(f"choice {i}")
        if n == 0 and i % 2: c.setEnabled(False)
        c.setMinimumSize(4, 4); c.setMaximumHeight(800 * 25 // many if many > 100 else 30); grid.addWidget(c, i // 25, i % 25)
w.show()
QTimer.singleShot(2500 if kind == "web" else 300, lambda: print(int(w.winId()), flush=True))
threading.Thread(target=lambda: (sys.stdin.read(), qt.exit()), daemon=True).start()
qt.exec()
