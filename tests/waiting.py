"""The two things Dive does while nobody looks, through the real Core with real models: a job in the background, and "when this has happened, do that".
Everything is made up: the job works in a temp folder, the condition is read from a small window of this test that never takes the keyboard. The desktop is the simulated one of coherence.py."""
import json, os, subprocess, sys, tempfile, time
if "window" in sys.argv:
    from PySide6.QtCore import Qt, QTimer
    from PySide6.QtWidgets import QApplication, QLabel, QVBoxLayout, QWidget
    app = QApplication([]); w = QWidget(); w.setWindowTitle("Holiday clip - Exporter"); w.setAttribute(Qt.WA_ShowWithoutActivating); w.setWindowFlag(Qt.WindowDoesNotAcceptFocus)
    now, box = QLabel("Exporting holiday.mp4, 41%"), QVBoxLayout(w); box.addWidget(QLabel("Previous export finished yesterday")); box.addWidget(now); w.resize(300, 90); w.show(); w.lower(); print(int(w.winId()), flush=True)
    QTimer.singleShot(9000, lambda: now.setText("Exporting holiday.mp4, 88%")); QTimer.singleShot(17000, lambda: (now.setText("holiday.mp4 exported, 212 MB"), print("done", flush=True))); app.exec(); sys.exit()
import coherence as co
from coherence import W, C
bad = 0


def check(what, ok, more=""):
    global bad
    bad += not ok; print("PASS" if ok else "FAIL", what, more, flush=True)


events = []; folder = tempfile.mkdtemp(prefix="dive_wait_"); work = tempfile.mkdtemp(prefix="dive_job_")
json.dump({"model": "auto"}, open(os.path.join(folder, "config.json"), "w"))
for name, text in {"monday.txt": "Mira: printer jammed again, 3 orders late", "tuesday.txt": "Sam: 5 orders late, courier came at noon", "wednesday.txt": "Mira: all on time, 0 orders late"}.items(): open(os.path.join(work, name), "w").write(text)
c = C.Core(lambda m: events.append((time.time(), m)), folder=folder, listen=False); a = c.agent
while not a.spare: time.sleep(.05)
a.spare.warm.wait(40)
W.reset(); W.front = "firefox"
win = subprocess.Popen([sys.executable, __file__, "window"], stdout=subprocess.PIPE, text=True); hwnd = int(win.stdout.readline())
real, asked = c.quiet.when, []
a.on_when = lambda what, then, h, title: (asked.append((what, then)), real(what, then, hwnd, "Holiday clip - Exporter"))  # the simulated desktop has no such window, so it is put in here
try:
    t0 = time.time(); c.submit(f"in the background, read the three notes in {work} and write total.txt there with how many orders were late altogether")
    check("the job starts at once and Dive is free", len(c.quiet.live()) == 1 and time.time() - t0 < 2, f"{time.time() - t0:.2f} s, {[j.model for j in c.quiet.live()]}")
    c.submit("when the export is finished, open the calculator"); end = time.time() + 15
    while not asked and time.time() < end: time.sleep(.05)
    check("the model hands the condition over", bool(asked), str(asked)); check("nothing is done early", W.front == "firefox")
    win.stdout.readline(); shown = time.time(); early = W.front == "calculator"
    while W.front != "calculator" and time.time() - shown < 40: time.sleep(.05)
    check("done once it is true, not before", W.front == "calculator" and not early, f"{time.time() - shown:.1f} s after it was on the screen, decided by {c.decider.model if not c.decider.problem else 'Haiku'}")
    out = os.path.join(work, "total.txt")
    while c.quiet.live() and time.time() - t0 < 150: time.sleep(.1)
    text = open(out, encoding="utf-8-sig").read() if os.path.exists(out) else ""
    check("the job's file is right", "8" in text, f"{time.time() - t0:.0f} s, {text.strip()[:120]!r}")
    time.sleep(1); says = [m["text"] for _, m in events if m["type"] == "state" and m.get("phase") == "say"]
    print("Dive said:", says)
    c.submit("how did that background job go"); time.sleep(9); print("asked about it:", [m["text"] for _, m in events if m["type"] == "state" and m.get("phase") == "say"][len(says):])
finally:
    win.terminate(); c.close()
print(f"{bad} failed" if bad else "all good"); os._exit(bool(bad))
