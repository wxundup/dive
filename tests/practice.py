"""A window to practise on: a list to drag from, one to drop on, a slider, a drawing area. Writes its state to a file."""
import json, sys
from PySide6.QtCore import Qt, QTimer
from PySide6.QtGui import QPainter, QPolygon
from PySide6.QtWidgets import *
app = QApplication([]); w = QWidget(); w.setWindowTitle("Dive practice"); g = QGridLayout(w); pts = []; held = []
class Pad(QWidget):
    def mousePressEvent(s, e): pts.append([e.position().toPoint().x(), e.position().toPoint().y()])
    def mouseMoveEvent(s, e): pts.append([e.position().toPoint().x(), e.position().toPoint().y()]); s.update()
    def paintEvent(s, e): p = QPainter(s); p.drawRect(0, 0, s.width() - 1, s.height() - 1); [p.drawLine(*a, *b) for a, b in zip(pts, pts[1:])]
a, b = QListWidget(), QListWidget(); a.addItems(["Alpha", "Beta", "Gamma", "Delta"]); a.setAccessibleName("From"); b.setAccessibleName("To")
for l in (a, b): l.setDragDropMode(QAbstractItemView.DragDrop); l.setDefaultDropAction(Qt.MoveAction); l.setSelectionMode(QAbstractItemView.ExtendedSelection)
s = QSlider(Qt.Horizontal); s.setRange(0, 200); s.setValue(100); s.setAccessibleName("bigrye volume"); pad = Pad(); pad.setMinimumSize(420, 220)
g.addWidget(a, 0, 0); g.addWidget(b, 0, 1); g.addWidget(s, 1, 0, 1, 2); g.addWidget(pad, 2, 0, 1, 2)
def save():
    box = lambda x: [x.mapToGlobal(x.rect().topLeft()).x(), x.mapToGlobal(x.rect().topLeft()).y(), x.width(), x.height()]
    json.dump(dict(a=[a.item(i).text() for i in range(a.count())], b=[b.item(i).text() for i in range(b.count())], sel=[i.text() for i in a.selectedItems()], slider=s.value(), pts=pts, dpr=w.devicePixelRatio()), open(sys.argv[1], "w"))
t = QTimer(interval=60, timeout=save); t.start(); w.setAttribute(Qt.WA_ShowWithoutActivating, "quiet" in sys.argv); w.resize(560, 620); w.show(); app.exec()
