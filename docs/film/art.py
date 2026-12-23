"""Draws the still pictures and the banner of the README. art.py banner|moods|panels. Needs `npm install` in ui-src. Results go to bench/film."""
import json, os, subprocess, sys, time
os.environ["QT_SCALE_FACTOR"] = "1.6"
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE)); sys.path[:0] = [ROOT, os.path.join(ROOT, "tests")]
from web import *
OUT = os.path.join(ROOT, "bench", "film"); os.makedirs(OUT, exist_ok=True); which = sys.argv[1]
if which != "panels":
    subprocess.run(["node", os.path.join(ROOT, "ui-src", "node_modules", "esbuild", "bin", "esbuild"), os.path.join(HERE, "art.js"), "--bundle", "--log-level=error", f"--outfile={OUT}/art.js"], check=True)
    size = (900, 372) if which == "banner" else (900, 204)
    page = Page(QUrl.fromLocalFile(os.path.join(HERE, which + ".html")).toString(), *size); spin(1500)
    page.v.grab().toImage().save(f"{OUT}/{which}.png")
    if which == "banner":
        im = page.v.grab().toImage(); fps, n = 25, 175
        film = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", f"{im.width()}x{im.height()}", "-r", str(fps), "-i", "-", "-c:v", "libx264rgb", "-crf", "0", "-preset", "ultrafast", f"{OUT}/banner.mkv"], stdin=subprocess.PIPE)
        for i in range(n):
            page.js(f"banner({i / fps});1"); spin(24); im = page.v.grab().toImage().convertToFormat(QImage.Format_RGB32); film.stdin.write(bytes(im.constBits()))
        film.stdin.close(); film.wait()
else:  # three views of the real panel, with invented data
    import app as A
    from PySide6.QtGui import QPainter, QColor
    now = time.time(); bridge = A.Bridge(); w = A.Shape(bridge); w.setAttribute(Qt.WA_DontShowOnScreen); w.resize(*A.Shape.SIZE); w.show(); spin(1500)
    send = lambda **m: bridge.event.emit(json.dumps(m)); js = lambda c: (w.page().runJavaScript(c), spin(450))
    look = dict(coat="apricot", ears="paddle", wear="none")
    steps = [dict(text="Open Notepad", kind="open", t=.7), dict(text="Type “Milk, eggs, rye bread”", kind="type", t=1.4), dict(text="Make it two dozen eggs", kind="you", t=1.9), dict(text="Press ctrl+s", kind="key", t=2.9)]
    tasks = [dict(at=now - 300, command="Write a shopping list in Notepad", steps=steps, result="Saved as Shopping list", status="done", secs=3.1),
             dict(at=now - 4000, command="What does the second email say?", steps=[], result="Dana wants to know if Friday lunch works.", status="done", secs=2.2),
             dict(at=now - 5000, command="Rename the photos in this folder to lowercase", steps=[], result="Renamed 24 photos", status="done", secs=2.6), dict(at=now - 9000, command="Turn the volume down", steps=[], result="Done", status="done", secs=.2)]
    def settings(**k): send(type="settings", settings=dict(mode="wake", wake=[dict(say="Hey Dive", heard=[])], talk_key="right ctrl", microphone=None, idle_mark=True, model="auto", background_model="opus", decider="free", memory=True, fast=False, behind=False, look=look, **k), cloud=True, claude=True, commands=[dict(name="focus time", about="Mutes the sound and opens Notepad", inputs=[], script=False)], keys=[], mics=[], notes={}, chatgpt=dict(on=True, busy=False, email="", models=[["a", "GPT-6.3 Astra"]], model="a"), memory=dict(who=[], how=[], late=[]))
    def called(name, value):
        if name == "set" and "look" in json.loads(value): look.update(json.loads(value)["look"]); settings()
    bridge.called.connect(called); settings(); send(type="listening", on=True, problem=None); send(type="history", tasks=tasks); send(type="state", phase="idle", text="", hint="", running=False)
    shots = []; snap = lambda: (spin(700), shots.append(w.grab().toImage()))
    click = lambda label: js(f"[...document.querySelectorAll('.item > button')].find(b=>b.innerText.startsWith('{label}')).click()")
    send(type="open"); spin(900); js("document.querySelectorAll('.item > button')[0].click()"); snap()
    js("document.querySelector('[aria-label=Settings]').click()"); click("Character")
    for n in ("Sky", "Round ears", "Headphones"): js(f"document.querySelector('.faces [aria-label=\"{n}\"]').click()")
    snap(); click("Character"); click("Model"); snap()
    import sketch
    look.update(coat="apricot", ears="paddle", wear="none"); settings(); send(type="close"); spin(600)
    send(type="state", phase="say", text="x", hint="", running=False, card=sketch.card(dict(title="How a refund is handled", text="Only old receipts need the manager.", view=dict(kind="flow", nodes=["Customer asks", {"text": "Under 7 days?", "shape": "diamond"}, "Money back", "Manager decides", "Write it in the log"], links=[[0, 1], [1, 2, "yes"], [1, 3, "no"], [2, 4], [3, 4]]))))
    spin(1500); shots.append(w.grab().toImage())
    from PIL import Image
    ground = Image.new("RGB", (1440, 1090), "#2c6e49")
    for im, x, y, deep in ((shots[0], 240, 14, 470), (shots[3], 240, 398, 1010), (shots[2], 720, 14, 1580), (shots[1], 1200, 14, 1400)):
        im.save(f"{OUT}/panel.png"); a = Image.open(f"{OUT}/panel.png"); a = a.crop((a.width // 2 - 352, 0, a.width // 2 + 352, deep)); a = a.resize((round(a.width * .68), round(a.height * .68)), Image.LANCZOS); ground.paste(a, (x - a.width // 2, y), a)
    ground.save(f"{OUT}/panels.png")
sys.stdout.flush(); os._exit(0)
