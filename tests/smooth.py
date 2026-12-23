"""How smooth the shape really is: time between painted frames while it changes, on the real screen. Shows the shape for about 15 seconds without taking the keyboard."""
import json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import app as A
from PySide6.QtCore import Qt, QEventLoop, QTimer
from PySide6.QtWidgets import QApplication
qt = QApplication([]); bridge = A.Bridge()
def spin(ms): l = QEventLoop(); QTimer.singleShot(int(ms), l.quit); l.exec()
def send(**m): bridge.event.emit(json.dumps(m))
def st(phase, text="", hint="", running=False, **k): send(type="state", phase=phase, text=text, hint=hint, running=running, **k)
w = A.Shape(bridge); w.setAttribute(Qt.WA_ShowWithoutActivating); w.appear(); spin(2500); painted = []
def js(code):
    got = []; w.page().runJavaScript(code, got.append); spin(120); return got[0] if got else None
js("""window.__t=[];(function(){const f=document.createElement('iframe');f.style.display='none';document.body.append(f);})();
const raf=(window.__realRaf||window.requestAnimationFrame).bind(window);(function g(n){__t.push(n);raf(g)})(performance.now());
window.__c=0;const d=CanvasRenderingContext2D.prototype.clearRect;CanvasRenderingContext2D.prototype.clearRect=function(...a){__c++;return d.apply(this,a)}""")
send(type="settings", settings=dict(mode="wake", talk_key="f10", idle_mark=True, model="haiku"), keys=[], mics=[], commands=[])
def part(name, go, ms=900):
    js("__t.length=0;__c=0;0"); t = time.time(); go(); spin(ms); r = json.loads(js("JSON.stringify([__t.slice(1).map((x,i)=>x-__t[i]),__c])")); took = time.time() - t; gaps = sorted(r[0])
    if gaps: print(f"{name:22} {len(gaps) / sum(gaps) * 1000:5.0f} fps  median {gaps[len(gaps)//2]:5.1f} ms  95% {gaps[int(len(gaps)*.95)]:5.1f}  worst {gaps[-1]:5.1f}   character drawn {r[1] / took:4.0f}/s")
part("idle", lambda: st("idle"), 1500)
part("idle to listening", lambda: st("listening", "Write a shopping"))
def talk():
    for i, t in enumerate("list in Notepad with milk and two dozen eggs".split()): st("listening", "Write a shopping " + " ".join("list in Notepad with milk and two dozen eggs".split()[:i + 1])); [send(type="level", value=.3 + .6 * (k % 3) / 3) or spin(30) for k in range(3)]
part("words arriving", talk, 300)
def work():
    for t, k in (("Open Notepad", "open"), ("Type “Milk, eggs”", "type"), ("Press ctrl+s", "key")): send(type="step", step=dict(text=t, kind=k, t=1)); st("working", t, running=True, kind=k); spin(380)
part("steps", work, 500); part("done", lambda: st("done", "Done", "3 steps in 1.2 s")); part("back to idle", lambda: st("idle"))
part("panel opens", lambda: send(type="open")); part("settings", lambda: js("document.querySelector('[aria-label=Settings]').click()")); part("panel closes", lambda: send(type="close")); sys.stdout.flush(); os._exit(0)
