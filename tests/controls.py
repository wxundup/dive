"""Clicks every control in the real app and checks what reaches the core. Commands are caught, so nothing touches the desktop.
Uses its own settings folder and leaves the microphone closed."""
import json, os, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import core as C
keys, pages = [""], []  # stands in for Windows Credential Manager, so a real key is never touched
C.keystore.load, C.keystore.save, C.keystore.remove = lambda: keys[0], lambda k: keys.__setitem__(0, k), lambda: keys.__setitem__(0, "")
C.keystore.check = lambda k: None if k == "sk-or-good" else "OpenRouter does not know this key"; C.webbrowser.open = pages.append; C.has_claude = lambda: False
import agent; agent.has_claude = lambda: False
import app as A
from PySide6.QtCore import QEventLoop, QTimer
from PySide6.QtWidgets import QApplication
folder = tempfile.mkdtemp(); os.makedirs(folder + "/data")
json.dump([dict(at=time.time() - 60, command="Open Notepad", steps=[dict(text="Open Notepad", kind="open", t=.4)], result="Done", status="done", secs=.5)], open(folder + "/data/history.json", "w"))
qt = QApplication([]); qt.setQuitOnLastWindowClosed(False); app = A.App(qt, folder, listen=False); ok = True
def spin(ms): l = QEventLoop(); QTimer.singleShot(ms, l.quit); l.exec()
def check(name, good): global ok; ok &= bool(good); print("PASS" if good else "FAIL", name)
def js(code, wait=350):
    got = []; app.shape.page().runJavaScript(code, got.append); spin(wait); return got[0] if got else None
click = lambda sel, n=0: js(f"document.querySelectorAll({json.dumps(sel)})[{n}].click()")
for _ in range(60):
    spin(200)
    if app.core and app.core.state["phase"] == "idle" and js("document.querySelector('.stage')?.dataset.view", 50) == "idle": break
core, ran, stops = app.core, [], []; core.submit = ran.append; core.stop = lambda: stops.append(1)
check("starts, loads and goes idle", js("document.querySelector('.stage').dataset.view") == "idle")
show = lambda: (app.shape.tell(type="open"), spin(600))
show(); check("panel lists the last task", "Open Notepad" in js("document.querySelector('.list').innerText"))
click(".item > button"); click(".again"); check("run again", ran == ["Open Notepad"]); check("panel closes when a command runs", js("document.querySelector('.stage').dataset.view", 500) == "idle")
show(); js("(()=>{const i=document.querySelector('.box input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,'scroll down');i.dispatchEvent(new Event('input',{bubbles:true}))})()"); click(".send"); check("typed command", ran[-1] == "scroll down")
show(); click("[aria-label='Stop listening']"); check("stop listening", not core.listening and js("!!document.querySelector('[aria-label=\"Start listening\"]')")); click("[aria-label='Start listening']"); check("start listening", core.listening)
click("[aria-label=Settings]"); click(".item > button", 0); click(".pick", 1); check("listen mode", core.cfg["mode"] == "open"); click(".pick", 0)
click(".item > button", 1); js("[...document.querySelectorAll('.pick')].find(b=>b.innerText.trim()=='F8').click()"); check("talk key", core.cfg["talk_key"] == "f8")
click("[role=switch]"); check("stay on screen", core.cfg["idle_mark"] is False); click("[role=switch]")
check("settings saved", json.load(open(folder + "/config.json"))["talk_key"] == "f8")
js("[...document.querySelectorAll('.item > button')].find(b=>b.innerText.includes('Clear history')).click()"); check("clearing asks once more", len(core.history) == 1)
js("[...document.querySelectorAll('.item > button')].find(b=>b.innerText.includes('Click again')).click()"); check("clear history", core.history == [])
named = lambda t: js(f"[...document.querySelectorAll('.item button')].find(b=>b.innerText.trim().startsWith({json.dumps(t)}))?.click()", 500)
page = lambda: js("document.querySelector('.list').innerText")
def paste(k): js(f"(()=>{{const i=document.querySelector('.key:not(.phrase) input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,{json.dumps(k)});i.dispatchEvent(new Event('input',{{bubbles:true}}))}})()"); click("[aria-label='Save the key']"); spin(300)
# --- the wake phrase
def phrase(t): js(f"(()=>{{const i=document.querySelector('.phrase input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,{json.dumps(t)});i.dispatchEvent(new Event('input',{{bubbles:true}}))}})()"); js("document.querySelector('.phrase button').click()", 500)
named("Wake phrase"); phrase("stop"); check("a word used all the time is refused", "comes up too often" in page() and len(core.cfg["wake"]) == 1)
phrase("Hey Jarvis"); check("a new phrase works at once and is saved", C.strip_wake("Hey Jarvis, next tab") == (True, "next tab") and json.load(open(folder + "/config.json"))["wake"][1]["say"] == "Hey Jarvis" and not js("document.querySelector('.phrase input').value"))
core.ears = type("Ears", (), dict(other="", known={"hey", "jarvis"}, listen=lambda s, on: None, mic=None))(); phrase("Zorblax"); check("an unusual word is learned by ear", "Say it 3 times" in page())
for t in ("Zor blacks.", "Zorblax", "Zor blacks"): core.on_heard(t, False)
js("1", 500); check("what it heard is kept", core.cfg["wake"][2]["heard"] == ["zor blacks"] and not core.teaching and "Also hears" in page()); core.ears = None
js("document.querySelector('[aria-label=\"Remove Hey Dive\"]').click()", 500); check("the old phrase can go", [p["say"] for p in core.cfg["wake"]] == ["Hey Jarvis", "Zorblax"] and not C.strip_wake("Hey Dive, next tab")[0] and "After “Hey Jarvis”" in page()); named("Wake phrase")
check("no model yet is said", "Dive needs a model" in page()); named("OpenRouter"); paste("nonsense"); check("a wrong key is refused", keys[0] == "" and "does not know" in page()); paste("sk-or-good"); check("a good key is saved and used", keys[0] == "sk-or-good" and core.cfg["model"] == C.CHEAP and "Key saved" in page())
check("the key is not left in the page or the settings", not js("document.querySelector('.key:not(.phrase) input').value") and "sk-or" not in open(folder + "/config.json").read()); named("Get a key"); check("get a key", pages == [C.PAGES["key"]]); named("Remove the key"); check("remove the key", keys[0] == "")
import threading; came = threading.Event(); acc = core.account
def pretend():
    acc.attempt = came; came.wait(5); acc.attempt = None; acc.data.update(refresh_token="r", email="me@example.com"); return True
acc.sign_in = pretend; acc.models = lambda: [["gpt-x-astra", "X Astra"], ["gpt-x-luna", "X Luna"]]; named("ChatGPT"); named("Continue with ChatGPT"); check("waits for the browser", "Waiting for the browser" in page()); came.set(); spin(900)
check("signed in and in use", core.cfg["model"] == "chatgpt" and core.agent.gpt == "gpt-x-luna"); show(); click("[aria-label=Settings]"); named("ChatGPT model"); named("X Astra"); check("another ChatGPT model", core.agent.gpt == "gpt-x-astra")
click("[aria-label=Settings]"); click("[aria-label=Settings]"); js("[...document.querySelectorAll('.item > button')].find(b=>b.innerText.includes('Signed in')).click()"); check("shows the account", "me@example.com" in page()); named("Manage usage"); check("manage usage", pages[-1] == C.PAGES["usage"])
acc.sign_out = lambda: acc.data.pop("refresh_token") and False; named("Sign out"); check("sign out, and it says when OpenAI did not confirm", not acc.on and "did not confirm" in page())
core.idle(); js("window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}))", 600); check("Escape closes", js("document.querySelector('.stage').dataset.view") == "idle")
core.running = True; core.asking = True; core.command = "x"; core.show("asking", "Deletes 14 files"); spin(500); click(".acts button", 1); check("Cancel", core.answered is False); click(".acts .yes"); check("Allow", core.answered is True)
core.asking = False; core.show("working", "Open Notepad", kind="open"); spin(400); show(); click("[aria-label=Stop]"); check("Stop", stops == [1])
# drawings and answers with a picture, from the agent's side to the screen and back
import glass, sketch; glass.Pane.cover = lambda self: None  # never on the user's screen
app.shape.tell(type="close"); core.running = False; core.asking = False; core.agent.ink = ["circle on 'x'"]; core.agent.on_cue({"k": "mark", "marks": [dict(shape="circle", box=(300, 300, 380, 320))], "hwnd": None, "words": None}); core.idle(); spin(600)
check("a mark from the agent reaches the glass", len(app.cues.glass.marks) == 1); app.shape.tell(type="hover", on=True); spin(600); click(".wipe"); spin(500); check("Clear drawing", not app.cues.glass.marks and not core.agent.ink and not js("!!document.querySelector('.wipe')"))
app.shape.tell(type="hover", on=False); core.show("say", "Tuesday was the longest.", hold=120, card=sketch.card(dict(title="Hours", text="Tuesday was the longest.", view=dict(kind="bars", items=[["Mon", 6], ["Tue", 9]])))); spin(700)
check("an answer with a chart", js("document.querySelectorAll('.c-bars > div').length") == 2); click(".card [aria-label=Close]"); spin(500); check("Close the answer", core.state["phase"] == "idle")
app.tray.hide(); sys.stdout.flush(); core.close(); os._exit(0 if ok else 1)
