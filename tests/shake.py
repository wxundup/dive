"""A hand that is not steady at the character, and whether the bar is ever seen without words while it closes. A hidden window, made-up mouse places."""
import os,sys,time
R=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); src=open(R+"/tests/hover.py",encoding="utf-8").read()
if len(sys.argv)>1: os.environ["DIVE"]=sys.argv[1]
sys.argv=["x"]; g={"__file__":R+"/tests/hover.py","__name__":"h"}; exec(compile(src[:src.index("windows = [Window(i)")],"hover","exec"),g); W=g["Window"]; w=W(0); w.appear(); spin=g["spin"]; spin(2500); mid=w.width()/2
def edge(y):
    for x in range(int(mid),int(mid)+90):
        if not w.near(x,y,w.ENTER): return x
e=edge(30); w.cur=(e-6,30); spin(700); n0=w.changes; end=time.time()+1.5; i=0
while time.time()<end: w.cur=(e+(12 if i%2 else -6),30); i+=1; spin(45)
print("shaking at the edge, open/closed changes:",w.changes-n0)
w.cur=(mid,30); spin(900); w.cur=g["AWAY"]; t=time.time(); seen=[]
while time.time()-t<.9:
    d=w.js("JSON.stringify({bar:+getComputedStyle(document.querySelector('.skin')).opacity,text:Math.max(0,...[...document.querySelectorAll('.body .row')].map(r=>{let o=1;for(let e=r;e&&!e.classList.contains('stage');e=e.parentElement)o*=+getComputedStyle(e).opacity;return o}))})")
    seen.append((time.time()-t,d["bar"],d["text"]))
empty=[s for s in seen if s[1]>.35 and s[2]<.1]; print("bar visible without words while closing: %d ms"%(1000*(empty[-1][0]-empty[0][0]) if len(empty)>1 else 0),"samples",len(seen)); g["os"]._exit(0)
