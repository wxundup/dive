"""The whole way with the real web and real Claude: a spoken sentence, the research, the report, then a question about it. Nothing opens on the screen. research_real.py ["sentence"]"""
import os, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from PySide6.QtGui import QGuiApplication; qt = QGuiApplication([])
import core as C
steps, opened, cues = [], [], []; t = time.time()
core = C.Core(lambda m: m["type"] == "state" and m["phase"] == "research" and (not steps or steps[-1] != m["text"]) and steps.append(m["text"]), cues.append, tempfile.mkdtemp(), listen=False)
H = core.agent.hands; H.show_file = opened.append; H.check = lambda: None
def blocked(*a, **k): raise RuntimeError("not available in this test")
H._send = H.open_url = H.open_app = H.focus = blocked
core.cfg["model"] = core.agent.model = "haiku"
core.submit(sys.argv[1] if len(sys.argv) > 1 else "Research the impact of music with lyrics versus music without lyrics on students while completing homework. Compile the findings in a way I can see with a diagram")
while (core.jobs or core.running or not core.history) and time.time() - t < 200: time.sleep(.05)
time.sleep(1); h = core.history[0]
print(f"{h['status']} in {h['secs']} s, {sum(s.startswith('Read') for s in steps)} pages tried, {len(steps)} steps shown, opened {len(opened)}\n{h['result']}")
if h.get("report"):
    print(core.kept[1]["title"], "|", core.kept[1]["view"]["kind"], "|", os.path.getsize(os.path.join(core.reports, h["report"])) // 1024, "KB"); import shutil; shutil.copy(os.path.join(core.reports, h["report"]), os.path.join(os.path.dirname(C.HERE), "dive", "bench", "shots", "report-real.html"))
    core.submit("what was the most important source"); time.sleep(.1)
    while core.running: time.sleep(.05)
    print("asked about it:", core.history[0]["result"], "| still open:", bool(core.kept))
    core.submit("okay write a birthday message to my grandmother"); time.sleep(.1); end = time.time() + 15
    while core.running and time.time() < end: time.sleep(.05)
    print("after another task, still open:", bool(core.kept))
core.close(); sys.stdout.flush(); os._exit(0)
