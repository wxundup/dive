"""Photographs the shape off-screen, with sample data that is not part of the app.
shots.py states | shots.py morph (frames of the changes) | shots.py cost (processor time while idle, asleep, listening)"""
import json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import app as A
from PySide6.QtCore import Qt, QEventLoop, QTimer, QRect
from PySide6.QtWidgets import QApplication
from PySide6.QtGui import QImage, QPainter, QColor
OUT = os.path.join(os.path.dirname(__file__), "..", "bench", "shots"); os.makedirs(OUT, exist_ok=True)
qt = QApplication([]); bridge = A.Bridge(); now = time.time()
def spin(ms): l = QEventLoop(); QTimer.singleShot(ms, l.quit); l.exec()
def send(**m): bridge.event.emit(json.dumps(m))
def st(phase, text="", hint="", running=False, **k): send(type="state", phase=phase, text=text, hint=hint, running=running, **k)
def step(text, kind): send(type="step", step=dict(text=text, kind=kind, t=1.2))
steps = [dict(text="Open Notepad", kind="open", t=.7), dict(text="Type “Milk, eggs, rye bread”", kind="type", t=1.4), dict(text="Make it two dozen eggs", kind="you", t=1.9), dict(text="Press ctrl+s", kind="key", t=2.9)]
tasks = [dict(at=now-300, command="Write a shopping list in Notepad", steps=steps, result="Done", status="done", secs=3.1),
         dict(at=now-4000, command="What does the second email say and does it need a reply before the end of the week, because I am away from Thursday", steps=[dict(text="Click Dana", kind="click", t=.8)], result="Dana wants to know if Friday lunch works. She needs an answer by Thursday.", status="done", secs=2.2),
         dict(at=now-90000, command="Delete the old screenshots", steps=[], result="Stopped", status="stopped", secs=4.0), dict(at=now-91000, command="Open the control panel", steps=[], result="Haiku did not answer in time", status="error", secs=25.0),
         dict(at=now-92000, command="Next tab", steps=[], result="Done", status="done", secs=.2), dict(at=now-93000, command="Turn the volume down", steps=[], result="Done", status="done", secs=.3), dict(at=now-94000, command="Scroll to the bottom", steps=[], result="Done", status="done", secs=.2)]
w = A.Shape(bridge); w.setAttribute(Qt.WA_ShowWithoutActivating); w.move(-6000, 80); w.resize(*w.SIZE); w.show(); spin(1500)
def base(ntasks=9):
    send(type="settings", settings=dict(mode="wake", talk_key="right ctrl", microphone="Microphone (Yeti Orb), MME", idle_mark=True, model="glm"), cloud=True, claude=True, commands=[dict(name="morning setup", about="Opens Discord, mail and the music player", inputs=[], script=False), dict(name="tidy downloads", about="Sorts the files in Downloads into folders by type", inputs=["folder"], script=True)], keys=["right ctrl", "right alt", "caps lock", "f8"], mics=[["Microphone (Yeti Orb), MME", "Microphone (Yeti Orb)"], ["Headset (Buds), MME", "Headset (Buds)"]])
    send(type="listening", on=True, problem=None); send(type="limits", windows=dict(five_hour=dict(utilization=.03, resetsAt=now+7000), seven_day=dict(utilization=.63, resetsAt=now+180000)))
    send(type="history", tasks=tasks[:ntasks]); st("idle")
def js(code): w.page().runJavaScript(code); spin(30)
def talk(n=14): [send(type="level", value=.25 + .7 * ((i * 7) % 5) / 5) or spin(35) for i in range(n)]
shots = []
def snap(crop=230): im = w.grab().toImage(); im.setDevicePixelRatio(1); shots.append(im.copy(QRect(0, 0, im.width(), crop)) if crop else im)
def sheet(name, cols):
    cw, ch = max(i.width() for i in shots), max(i.height() for i in shots); rows = -(-len(shots) // cols)
    s = QImage(cw * cols, ch * rows, QImage.Format_RGB32); s.fill(QColor("#dfe4e8")); p = QPainter(s)
    for n, im in enumerate(shots):
        x, y = n % cols * cw, n // cols * ch
        if (n % cols + n // cols) % 2: p.fillRect(x, y, cw, ch, QColor("#20262d"))
        p.drawImage(x, y, im)
    p.end(); s.save(f"{OUT}/{name}.png"); shots.clear()
base(); spin(900); which = sys.argv[1] if len(sys.argv) > 1 else "states"
if which == "states":
    snap(); send(type="listening", on=False, problem=None); spin(2200); snap(); send(type="listening", on=True, problem=None)
    send(type="hover", on=True); spin(700); snap(); send(type="hover", on=False)
    st("listening"); talk(); snap(); st("listening", "Write a shopping list in Notepad"); talk(); snap()
    st("listening", "Write a shopping list in Notepad with milk and two dozen eggs and rye bread and then save it on the desktop as"); talk(); snap()
    st("working", "Write a shopping list in Notepad", running=True); spin(150)
    for s in steps: step(s["text"], s["kind"]); st("working", s["text"], running=True, kind=s["kind"]); spin(350)
    snap(); spin(3200); snap(); step("Play: reach 5 points", "reflex"); st("working", "Play: reach 5 points", running=True, kind="reflex"); spin(500); snap()
    st("listening", "and turn on the weekly", running=True); step("Type “Anna Smith”", "type"); talk(12); snap()
    st("asking", "Permanently deletes 14 files", "x", True); spin(700); snap()
    st("done", "Done", "5 steps in 3.1 s"); spin(700); snap(); st("say", tasks[1]["result"]); spin(900); snap()
    st("stopped", "Stopped", "Say what to do instead, or “continue”"); spin(700); snap(); st("error", "Can't open the microphone", "Pick another one in settings, or check that it is plugged in"); spin(700); snap()
    st("say", " ".join([tasks[1]["result"], tasks[1]["command"]] * 2)); spin(1200); snap(); sheet("states", 3)
    st("idle"); send(type="open"); spin(900); snap(0); js("document.querySelectorAll('.item > button')[0].click()"); spin(600); snap(0)
    js("document.querySelectorAll('.item > button')[1].click()"); spin(600); snap(0)
    js("document.querySelector('[aria-label=Settings]').click()"); spin(700); snap(0); js("document.querySelectorAll('.item > button')[0].click()"); spin(600); snap(0)
    base(0); js("document.querySelector('[aria-label=Settings]').click()"); spin(700); snap(0); sheet("panel", 3)
elif which == "cards":  # answers with a picture
    import sketch
    for c in [dict(title="Hours this week", text="Tuesday was the longest day, with 9 hours.", view=dict(kind="bars", unit="h", items=[["Monday", 6], ["Tuesday", 9], ["Wednesday", 7.5], ["Thursday", 4], ["Friday, the day of the summer party", 2.25]])),
              dict(title="Visitors since March", text="Up by about a third, with one dip in June.", view=dict(kind="line", items=[["March", 1200], ["April", 1310], ["May", 1490], ["June", 1280], ["July", 1520], ["August", 1610]])),
              dict(title="The two plans compared", text="The yearly plan saves $24.", view=dict(kind="table", columns=["", "Monthly", "Yearly"], rows=[["Price a year", "$120", "$96"], ["Cancel any time", "Yes", "No"], ["Storage", "50 GB", "200 GB"]])),
              dict(title="Turn on two-step sign-in", view=dict(kind="steps", items=["Open Settings and choose Security", "Select Two-step sign-in, then Turn on", "Scan the code with your phone and type the six digits it shows"])),
              dict(title="How a mail is handled", text="Only mail from people needs you.", view=dict(kind="flow", nodes=["Mail arrives", {"text": "From a person?", "shape": "diamond"}, "Reply today", "Archive it", "Done"], links=[[0, 1], [1, 2, "yes"], [1, 3, "no"], [2, 4], [3, 4], [4, 0, "next"]])),
              dict(title="Profit by quarter", text="The second quarter lost money.", view=dict(kind="bars", unit="$", items=[["Q1", 1400], ["Q2", -620], ["Q3", 880]])),
              dict(title="Build steps", view=dict(kind="flow", way="right", nodes=["Code", "Test", "Ship"], links=[[0, 1], [1, 2, "passes"]])),
              dict(title="A very long title that the model wrote although it was asked for a short one", text="And a text without spaces: " + "abcdefghij" * 9, view=dict(kind="table", columns=["Name"], rows=[["x" * 60, "12"]]))]:
        st("say", c.get("text") or c["title"], card=sketch.card(c)); spin(1300); snap(0)
    st("idle"); send(type="ink", on=True); send(type="hover", on=True); spin(800); snap(0); sheet("cards", 3)
elif which == "research":  # reading in the background, the finished report, and the wake phrases
    import research; research_card = lambda **k: st("say", "x", card={**sketch.card(k), "report": "a.html"})
    import sketch
    for text, kind in (("Search music with lyrics and reading comprehension", "search"), ("Read journalofcognition.org", "read")): st("research", text, "Research", kind=kind, began=time.time() - 12); spin(900); snap()
    research_card(title="Lyrics and instrumental music while studying", text="Music with lyrics lowered memory scores a little in a study of 136 students. Instrumental music made no clear difference, although many students feel that it helps. " + "The evidence comes from small studies, mostly with college students, so it points in a direction and settles nothing. " * 3, view=dict(kind="flow", nodes=["Lyrics playing", "Speech competes for attention", "Recall drops a little"], links=[[0, 1], [1, 2, "so"]])); spin(1300); snap(0)
    research_card(title="Lyrics against silence, drop in score", text="Lyrics lowered every score a little. " * 9, view=dict(kind="bars", items=[["Recall", -.32], ["Pictures", -.33], ["Reading", -.19]], unit="d")); spin(1300); snap(0)
    say = lambda t=None, note=None, all=(dict(say="Hey Dive", heard=[]),): (send(type="settings", settings=dict(wake=list(all)), notes=dict(wake=note) if note else {}, claude=True), send(type="teach", say=t and t[0], heard=t[1] if t else [], of=3), spin(600), snap(0))
    send(type="open"); spin(700); js("document.querySelector('[aria-label=Settings]').click()"); spin(500); js("[...document.querySelectorAll('.item > button')].find(b=>b.innerText.startsWith('Wake')).click()"); spin(500)
    say(); say(note="“Stop” comes up too often in normal talk. Pick a rarer word"); say(("Zorblax", ["Zor blacks"]), all=(dict(say="Hey Jarvis", heard=[]), dict(say="Zorblax", heard=["zor blacks"]))); say(all=(dict(say="Hey Jarvis", heard=[]), dict(say="Assistant", heard=[]), dict(say="Zorblax", heard=["zor blacks", "so black"])))
    send(type="close"); send(type="history", tasks=[{**tasks[0], "command": "Why do cats purr", "result": "Mostly to keep calm.", "report": "a.html"}]); st("idle"); spin(500); send(type="open"); spin(700); js("document.querySelectorAll('.item > button')[0].click()"); spin(600); snap(0); sheet("research", 3)
elif which == "look":  # choosing the character, and talk that is not for Dive
    def pick(name): js("document.querySelector('.faces [aria-label=\"%s\"]').click()" % name)
    keep = {}
    def on(name, value):
        if name == "set" and "look" in json.loads(value): keep.update(json.loads(value)["look"]); send(type="settings", settings=dict(look=dict(keep)), cloud=True, claude=True)
    bridge.called.connect(on)
    send(type="open"); spin(700); js("document.querySelector('[aria-label=Settings]').click()"); spin(500); js("[...document.querySelectorAll('.item > button')].find(b=>b.innerText.startsWith('Character')).click()"); spin(500); js("document.querySelector('.faces').scrollIntoView({block:'center'})"); spin(300); snap(0)
    for names in (("Moss", "Round ears", "Headphones"), ("Sky", "Pointed ears", "Bow tie"), ("Rose", "Floppy ears", "Beanie"), ("Slate", "Paddle ears", "Nothing")): [pick(n) or spin(150) for n in names]; spin(600); snap(0)
    pick("Apricot"); send(type="close"); spin(700)
    send(type="overhear", on=True); spin(700); snap(0); sheet("look", 3)
    st("working", "Type “Milk, eggs”", running=True, kind="type"); step("Type “Milk, eggs”", "type"); spin(700); snap(); send(type="overhear", on=False); spin(700); snap(); st("done", "Done", "1 step in 1.1 s"); send(type="overhear", on=True); spin(700); snap(); sheet("overhear", 3)
elif which == "behind":  # work in the background: how it shows at rest, on hover, in the list, and when it is done or asks
    jobs = lambda *j: send(type="jobs", jobs=[dict(id=str(i), title=t, status=a, step=b, steps=4, began=time.time() - 75, secs=75, result="", model="claude-opus-5-6") for i, (t, a, b) in enumerate(j)])
    base(); jobs(("Compare the three printers", "working", "Read tomsguide.com")); spin(700); snap(0); send(type="hover", on=True); spin(800); snap(0)
    jobs(("Compare the three printers", "asking", "")); spin(700); snap(0); send(type="hover", on=False); send(type="open"); spin(900); snap(0)
    jobs(("Compare the three printers", "working", "Read tomsguide.com"), ("When the export is finished", "waiting", "Watching Exporter"), ("Sum up the week", "asking", "")); spin(600); snap(0)
    jobs(*[(f"Task number {i}", "working", "Search") for i in range(7)]); spin(600); snap(0); send(type="close"); jobs(); spin(600)
    st("say", "The cheaper printer wins.", card=dict(title="Compare the three printers", text="The cheaper printer wins. Its price is from March, so check it before you order.", view=None, job="1", files=1)); spin(1200); snap(0); sheet("behind", 4)
elif which == "code":
    base(); script = "$out = Join-Path $Pictures 'Small'; New-Item -ItemType Directory -Force $out | Out-Null\nGet-ChildItem $a.folder -Filter *.png | ForEach-Object { Copy-Item $_.FullName (Join-Path $out $_.Name) }\nWrite-Output 'Copied'"
    st("asking", "Run this script? Copies every PNG in a folder to Pictures, Small", "x", True, code=script + "\nfolder = C:/Users/me/Downloads"); spin(900); snap(0)
    st("asking", "Run this script? Sorts files", "x", True, code=(script + "\n") * 5); spin(900); snap(0)
    st("idle"); send(type="open"); spin(900); js("document.querySelector('[aria-label=Settings]').click()"); spin(700); js("[...document.querySelectorAll('.item > button')].find(b=>b.innerText.includes('Saved')).click()"); spin(700); snap(0); sheet("code", 3)
elif which == "ask":
    base(); q = lambda text="Send “I can come on Friday” in @Mira - Discord?", hint="Say yes or no, or what to change", **k: (st("asking", text, hint, True, **k), spin(700), snap(0 if k.get("code") else 230))
    q(); q(heard="yeah go for it"); q(heard="… can you change it to Saturday and say that I will bring the"); q(hint="It goes to Mira, on Discord, as “I can come on Friday.”"); q(hint="You’re on a call, so say “allow it”"); q("Run this script? Moves the photos from Downloads to Pictures", hint="It moves every .jpg file from Downloads into Pictures. Nothing else.", code="Get-ChildItem $Downloads -Filter *.jpg | Move-Item -Destination $Pictures"); sheet("ask", 3)
elif which == "accounts":
    me = dict(on=True, busy=False, email="someone@example.com", models=[["a", "GPT-6.3 Astra"], ["b", "GPT-6 Luna"]], model="b"); no = dict(on=False, busy=False, email="", models=[])
    def acc(open_, model="haiku", **k):
        base(0); send(type="settings", settings=dict(mode="wake", talk_key="right ctrl", idle_mark=True, model=model), keys=["f8"], mics=[], commands=[], **{**dict(cloud=False, claude=False, chatgpt=no, notes={}), **k})
        send(type="open"); spin(700); js("document.querySelector('[aria-label=Settings]').click()"); spin(600)
        if open_: js("[...document.querySelectorAll('.item > button')].find(b=>b.innerText.startsWith('%s')).click()" % open_); spin(600)
        snap(0); send(type="close"); spin(500)
    base(0); send(type="settings", settings=dict(model="haiku"), chatgpt=no, cloud=False, claude=False, commands=[]); send(type="open"); spin(900); snap(0); send(type="close"); spin(500)
    acc("ChatGPT"); acc("ChatGPT", chatgpt={**no, "busy": True}); acc("ChatGPT\\n", "chatgpt", chatgpt=me, claude=True); acc("OpenRouter", notes=dict(openrouter="OpenRouter does not know this key")); acc("OpenRouter", "glm", cloud=True); acc("Model", "glm", cloud=True, claude=True); sheet("accounts", 3)
elif which == "top":  # the highest pixel the shape reaches while it hops, stretches and shouts
    import numpy as np
    def top(name, go, ms=2600):
        go(); best, end = 999, time.time() + ms / 1000
        while time.time() < end:
            send(type="level", value=1); spin(12); im = w.grab().toImage().convertToFormat(QImage.Format_RGBA8888)
            a = np.frombuffer(im.constBits(), np.uint8).reshape(im.height(), im.bytesPerLine())[:, 3::4]; rows = np.nonzero((a > 128).any(1))[0]
            if len(rows): best = min(best, int(rows[0]))
        print(f"{name}: {best} px below the edge", flush=True)
    top("listening", lambda: st("listening")); top("working", lambda: st("working", "Open Notepad", running=True), 5000); top("done", lambda: st("done", "Done", "1 step in 1 s")); top("back to idle", lambda: st("idle"), 5000); top("panel", lambda: send(type="open"))
    send(type="close"); top("idle", lambda: None, 14000)
elif which == "react":  # milliseconds from the event to the shape having moved
    def lag(name, go):
        probe = """window.t0=performance.now();window.lag=null;(function(){const b=document.querySelector('.body'),w=b.style.width,h=b.style.height;(function f(){if(b.style.width!==w||b.style.height!==h){window.lag=performance.now()-t0;return}requestAnimationFrame(f)})()})()"""
        w.page().runJavaScript(probe); go(); spin(700); w.page().runJavaScript("window.lag", lambda v: print(name, v and round(v), "ms")); spin(60)
    for n in range(2):
        lag("listening", lambda: st("listening")); lag("words", lambda: st("listening", "Write a shopping list")); lag("working", lambda: st("working", "Open Notepad", running=True)); lag("asking", lambda: st("asking", "Deletes 14 files", "", True)); lag("idle", lambda: st("idle")); lag("panel", lambda: send(type="open")); send(type="close"); spin(500)
elif which == "cues":  # the marks on the screen, frame by frame, over a drawn-up window
    from cues import Cues
    c = Cues(); X, Y = -5000, 200
    def film(m, *when):
        c.show(m); t = time.time()
        for ms in when:
            while (time.time() - t) * 1000 < ms: spin(4)
            im = QImage(300, 170, QImage.Format_RGB32); im.fill(QColor("#ffffff")); p = QPainter(im); p.setPen(QColor("#8795a1")); p.fillRect(60, 60, 180, 40, QColor("#e6ebef")); p.drawText(QRect(60, 60, 180, 40), Qt.AlignCenter, "Save draft")
            for k in (c.outline, c.splash, c.trail):
                if k.isVisible(): g = k.grab().toImage(); g.setDevicePixelRatio(1); p.drawImage(k.corner[0] - X, k.corner[1] - Y, g)
            p.end(); shots.append(im)
        spin(700); c.show({"k": "clear"})
    B = [X + 60, Y + 60, X + 240, Y + 100]
    film(dict(k="click", x=X + 150, y=Y + 80, box=B, came=(X - 400, Y + 300)), 20, 60, 120, 220, 340); film(dict(k="type", x=0, y=0, box=B), 20, 60, 120, 300, 500); film(dict(k="scroll", x=X + 150, y=Y + 80, dy=-5), 40, 100, 180, 260, 380); film(dict(k="ask", x=0, y=0, box=B), 30, 80, 200, 700, 1200); sheet("cues", 5)
elif which == "morph":
    def run(n=6, gap=22): [(spin(gap), snap(int(sys.argv[2]) if len(sys.argv) > 2 else 230)) for _ in range(n)]
    st("listening", "Write a shopping"); run(); spin(400); st("working", "Open Notepad", running=True); step("Open Notepad", "open"); spin(300); step("Press ctrl+n", "key"); st("working", "Press ctrl+n", running=True); run(); spin(400)
    st("asking", "Permanently deletes 14 files", "", True); run(); spin(500); st("done", "Done", "2 steps in 1.1 s"); run(); spin(500); st("idle"); run(); spin(500)
    send(type="open"); run(); sheet("morph", 6)
else:
    import psutil
    me = psutil.Process()
    def cost(name, s=5):
        ps = [me] + me.children(recursive=True); a = sum(sum(p.cpu_times()[:2]) for p in ps); spin(s * 1000); b = sum(sum(p.cpu_times()[:2]) for p in ps); print(f"{name}: {(b - a) / s * 100:.1f}% of one core")
    print("memory", sum(p.memory_info().rss for p in [me] + me.children(recursive=True)) // 2**20, "MB")
    spin(6500); cost("idle", 9); send(type="listening", on=False, problem=None); cost("asleep"); send(type="listening", on=True, problem=None); st("listening", "Write a list"); [send(type="level", value=.5) for _ in range(3)]; cost("listening"); st("working", "Open Notepad", running=True); cost("working"); w.hide(); cost("hidden")
sys.stdout.flush(); os._exit(0)
