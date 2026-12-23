"""Times each stage. Reads the screen in memory only; the model sees a drawn window."""
import sys, os, time, statistics as S, ctypes
ctypes.windll.shcore.SetProcessDpiAwareness(2)
R=os.path.dirname(os.path.dirname(os.path.abspath(__file__))); sys.path[:0]=[R, R+"/tests"]
med=lambda f,n=7:(lambda x:(round(S.median(x)*1000),round(max(x)*1000)))([ (lambda t:(f(),time.perf_counter()-t)[1])(time.perf_counter()) for _ in range(n)])
which=sys.argv[1]
if which=="look":
    import screen, win32gui, win32api
    e=screen.Eyes(); time.sleep(1.5); e.look()
    v=e.look(); print("elements",len(v.elements),"size",v.size,"jpeg KB",len(v.jpeg)*3//4096)
    print("look ms median/max",med(e.look)); mon=win32api.GetMonitorInfo(win32api.MonitorFromWindow(win32gui.GetForegroundWindow(),2))["Monitor"]
    print("monitor",mon,"grab",med(lambda:screen.grab(mon))); print("settle",med(lambda:e.settle(lambda:None)))
if which=="model":
    import agent, base64, io
    from PIL import Image
    from plan_live import view, im
    from screen import View
    def small(w):
        i=im.resize((w,round(im.height*w/im.width))); b=io.BytesIO(); i.save(b,"JPEG",quality=70); return base64.b64encode(b.getvalue()).decode()
    def run(name, content, n=6, model=None):
        if model: agent.MODEL=model
        b=agent.Haiku(); b.warm.wait(30); f=[];a=[]
        for i in range(n):
            t=time.perf_counter(); b._send(content(i)); first=None
            for x in agent.lines_to_actions(b._reply()): first=first or time.perf_counter()-t
            f.append(first or 9); a.append(time.perf_counter()-t)
        b.close(); print(f"{name:28} first action {S.median(f):.2f} (min {min(f):.2f} max {max(f):.2f})  whole {S.median(a):.2f}",flush=True)
    cmds=["Open the email from Dana","Open settings","Open the bank mail","Click compose","Open the email from Dana","Open settings"]
    txt=lambda i:f"Command: {cmds[i]}\nActive window: 'Mail'\nOpen windows: ['Mail']\nControls:\n{view.listing()}"
    img=lambda d:(lambda i:[{"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":d}},{"type":"text","text":txt(i)}])
    for _ in range(2):
        run("haiku image 1568",img(small(1568))); run("haiku image 1024",img(small(1024))); run("haiku image 768",img(small(768))); run("haiku text only",lambda i:txt(i))
if which=="ears":
    import numpy as np, wave, ears
    got=[]; e=ears.Ears(on_heard=lambda t,f:got.append((time.perf_counter(),t)))
    for n in ("fill","long","fix","after"):
        f=wave.open(f"{R}/bench/say-{n}.wav"); a=np.frombuffer(f.readframes(f.getnframes()),np.int16).astype(np.float32)/32768
        a=a[:np.nonzero(abs(a)>.01)[0][-1]+800]; a=np.concatenate([a,np.zeros(32000,np.float32)]); t0=time.perf_counter(); end=t0+(len(a)-32000)/16000
        for i in range(0,len(a)-512,512): e._audio.append(a[i:i+512]); e._wake.set(); time.sleep(max(0,t0+(i+512)/16000-time.perf_counter()))
        time.sleep(.3); print(n,f"last word to text {got[-1][0]-end:.2f} s",got[-1][1],flush=True)
sys.stdout.flush(); os._exit(0)
