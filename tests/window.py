"""A throwaway window for the end-to-end test. Writes its state to a file."""
import json, sys
from PySide6.QtWidgets import *
app = QApplication([]); w = QWidget(); w.setWindowTitle("Dive practice"); w.resize(900, 560); g = QFormLayout(w)
s = {"clicks": []}
def save(): s.update(name=name.text(), city=city.text(), news=news.isChecked(), size=size.currentText()); open(sys.argv[1], "w").write(json.dumps(s))
name, city, news, size = QLineEdit(), QLineEdit(), QCheckBox("Weekly newsletter"), QComboBox(); size.addItems(["Small", "Medium", "Large"])
name.setAccessibleName("Name"); city.setAccessibleName("City"); size.setAccessibleName("Size")
g.addRow("Name", name); g.addRow("City", city); g.addRow("Size", size); g.addRow(news)
for b in ("Save draft", "Delete account"):
    x = QPushButton(b); x.clicked.connect(lambda _=0, b=b: (s["clicks"].append(b), save())); g.addRow(x)
name.textChanged.connect(save); city.textChanged.connect(save); news.toggled.connect(save); size.currentTextChanged.connect(save)
save(); w.show(); w.raise_(); w.activateWindow(); app.exec()
