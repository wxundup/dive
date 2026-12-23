"""Renders a finished report as a page, hidden: desktop and phone, dark and light. report.py [report.json]"""
import json, os, sys, tempfile
import web
from PySide6.QtCore import Qt
from PySide6.QtGui import QImage
import research
HERE = os.path.dirname(os.path.abspath(__file__)); OUT = os.path.join(HERE, "..", "bench", "shots"); os.makedirs(OUT, exist_ok=True)
SAMPLE = {"title": "Why cats purr", "answer": "Cats purr when they are content, and also when they are hurt or afraid. One study of 44 cats found frequencies from 25 to 150 Hz, but none has shown that the sound heals.",
          "findings": [{"head": f"Finding {i} written as one full sentence that is long enough to wrap", "text": "Forty-four cats were recorded, and most of the energy lay between 25 and 50 Hz. " * 2, "sources": [1, 2]} for i in (1, 2, 3)],
          "chart": {"title": "Loudest frequency of the purr", "kind": "line", "items": [["Kitten", 21], ["One year", 25], ["Five years", 27], ["Ten years", 26]], "unit": "Hz", "text": "The pitch hardly changes with age.", "sources": [1]},
          "diagram": {"title": "How a purr starts", "nodes": ["Brain sends a rhythm", "Muscles in the throat open and close", "Air hums in and out", "Purr"], "links": [[0, 1], [1, 2], [2, 3]]},
          "unsure": ["No study has compared purring and silent cats after an injury."], "sources": [{"url": "https://example.org/purr", "title": "The felid purr", "who": "Journal of Sound", "year": 2001}, {"url": "https://example.com/cats/" + "very-long-address-" * 8, "title": "Cats <script>alert(1)</script>", "who": "Example"}]}
r = json.load(open(sys.argv[1], encoding="utf-8")) if len(sys.argv) > 1 else research.check(SAMPLE, [s["url"] for s in SAMPLE["sources"]], ["https://example.org/purr"])
path = research.save(r, "Why do cats purr, and does it help them heal?", tempfile.mkdtemp())
ok = True
def check(name, good, extra=""):
    global ok; ok &= bool(good); print("PASS" if good else "FAIL", name, extra)
for scheme in (Qt.ColorScheme.Dark, Qt.ColorScheme.Light):
    web.qt.styleHints().setColorScheme(scheme); name = scheme.name.lower()
    for w in (1280, 390):
        p = web.Page("file:///" + path.replace("\\", "/"), w, 900); web.spin(1300)
        tall = int(p.js("document.documentElement.scrollHeight") or 900)
        check(f"{name} {w}: nothing sticks out", (p.js("document.documentElement.scrollWidth") or 9999) <= w, f"height {tall}")
        check(f"{name} {w}: every finding and source is there", p.js("document.querySelectorAll('h2').length") >= len(r["findings"]) + 2 and p.js("document.querySelectorAll('.all li').length") == len(r["sources"]))
        check(f"{name} {w}: words from pages stay words", p.js("document.querySelectorAll('.all script').length") == 0)
        p.v.resize(w, min(tall, 5000)); web.spin(700)
        a = p.picture(); QImage(a.data, a.shape[1], a.shape[0], a.shape[1] * 3, QImage.Format_RGB888).save(os.path.join(OUT, f"report-{name}-{w}.png"))
print("size", os.path.getsize(path) // 1024, "KB"); sys.stdout.flush(); os._exit(0 if ok else 1)
