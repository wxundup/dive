"""Do the names on the screen right now pull ordinary speech off course? hints.py <folder with ref.json, c0.npy and n0.npy>"""
import json, os, re, sys, time, numpy as np
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import ears; from core import Core
d = sys.argv[1]; ref = json.load(open(d + "/ref.json")); e = ears.Ears()
c = Core(lambda m: None, listen=False); time.sleep(4); c.view = c.agent.eyes.look(); names = c.names()
norm = lambda t: re.sub(r"[^a-z' ]", " ", t.lower().replace("-", " ")).replace("mister", "mr").split()
def wrong(r, h):
    row = list(range(len(h) + 1))
    for i, a in enumerate(r, 1):
        p, row[0] = row[0], i
        for j, b in enumerate(h, 1): p, row[j] = row[j], min(row[j] + 1, row[j - 1] + 1, p + (a != b))
    return row[-1]
print(len(names), "names,", ears.spell(names, e.known).count("/") + 1, "used")
for label, h in (("without", []), ("with", names)):
    e.hints = lambda: h
    for k in "cn":
        bad = n = 0; t = time.time(); sec = 0
        for i in range(0, 44, 2):
            a = np.load(f"{d}/{k}{i}.npy"); sec += len(a) / 16000; bad += wrong(norm(ref[i]), norm(e._hear_again(a))); n += len(norm(ref[i]))
        print(label, {"c": "clean", "n": "noisy"}[k], f"{bad / n * 100:.1f}% wrong, {(time.time() - t) / sec * 1000:.0f} ms per second of speech", flush=True)
a = np.load(f"{d}/c0.npy")[:48000]; t = time.time(); [e._hear_again(a) for _ in range(5)]; print("3 s command:", round((time.time() - t) / 5 * 1000), "ms")
c.close(); os._exit(0)
