"""What Dive costs: start-up time, memory and processor time of the whole program, in a throwaway folder. No microphone: sound files are played into it.
cost.py [path to dive.exe]   Without a path it measures the Python version."""
import json, os, subprocess, sys, tempfile, time, wave
HERE = os.path.dirname(os.path.abspath(__file__))
PHASES = [("quiet", 12), ("speech", 12), ("working", 8)]
if len(sys.argv) > 2 and sys.argv[1] == "--child":
    sys.path.insert(0, os.path.dirname(HERE)); say = lambda t: print(t, flush=True)
    import app as A, ears, numpy as np, threading
    from PySide6.QtWidgets import QApplication
    ears.Ears._want_mic = lambda self: None
    qt = QApplication([]); qt.setQuitOnLastWindowClosed(False); a = A.App(qt, folder=sys.argv[2])
    a.bridge.called.connect(lambda n, v: n == "ready" and say("window"))
    def play(audio, secs):
        t0 = time.perf_counter(); n = 0
        while time.perf_counter() - t0 < secs:
            a.core.ears._audio.append(audio[n * 512 % (len(audio) - 512):][:512]); a.core.ears._wake.set(); n += 1; time.sleep(max(0, t0 + n * .032 - time.perf_counter()))
    def run():
        while not (a.core and a.core.ears and getattr(a.core.ears, "ready", True)): time.sleep(.02)
        time.sleep(.3)
        noise = np.random.default_rng(1).normal(0, .0008, 16000 * 4).astype(np.float32); play(noise, 1); say("ears"); time.sleep(3)
        with wave.open(os.path.join(HERE, "..", "bench", "say-story.wav")) as f: talk = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768
        for name, secs in PHASES:
            say("phase " + name)
            if name == "working":
                for i in range(secs * 2): a.out.emit(dict(type="state", phase="working", text=f"Step {i}", hint="", running=True, kind="click")); a.out.emit(dict(type="step", step=dict(text=f"Step {i}", kind="click", t=1.0))); time.sleep(.5)
            else: play(noise if name == "quiet" else talk, secs)
        say("end"); time.sleep(5)
    threading.Thread(target=run, daemon=True).start(); qt.exec(); sys.exit()
import psutil
folder = tempfile.mkdtemp(prefix="dive_cost_"); json.dump({"model": "haiku", "decider": "off", "mode": "key"}, open(os.path.join(folder, "config.json"), "w"))
exe = [os.path.abspath(p) for p in sys.argv[1:2]]; t0 = time.perf_counter()
p = subprocess.Popen([*exe, "--cost", folder, os.path.join(HERE, "..", "bench", "say-story.wav")] if exe else [sys.executable, __file__, "--child", folder], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, errors="replace")
def tree():
    top = psutil.Process(p.pid); return [top] + [c for c in top.children(recursive=True) if c.name().lower() not in ("claude.exe", "node.exe", "conhost.exe", "git.exe", "bash.exe", "cmd.exe", "powershell.exe")]
def cpu(): return sum(sum(q.cpu_times()[:2]) for q in tree())
mark = None
for line in p.stdout:
    line = line.strip(); now, used = time.perf_counter(), cpu() if line != "" else 0
    if mark: print(f"{mark[0]:8} processor {100 * (used - mark[2]) / (now - mark[1]):5.1f} % of one core", flush=True); mark = None
    if line in ("window", "ears"): print(f"{line:8} ready after {now - t0:.2f} s", flush=True)
    if line.startswith("phase"): mark = (line[6:], now, used)
    if line == "end":
        own = tree(); print("memory  ", round(sum(q.memory_full_info().uss for q in own) / 2**20), "MB in", len(own), "processes:", ", ".join(f"{q.name()} {q.memory_full_info().uss >> 20}" for q in own)); break
subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], capture_output=True)
