"""Whether a fresh install can hear: loads the speech models and plays them one recorded command. No microphone, no other model."""
import os, sys, time, wave
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(HERE))
import app  # the same order as in Dive: Qt brings the C++ runtime that the speech libraries need
import numpy as np
from ears import Ears
heard = []; ears = Ears(on_heard=lambda text, forced: heard.append(text)); ears.listen(False)
with wave.open(os.path.join(HERE, "..", "bench", "say-fill.wav")) as f: a = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768
a = np.concatenate([a, np.zeros(32000, np.float32)])
for i in range(0, len(a) - 512, 512): ears._audio.append(a[i:i + 512]); ears._wake.set(); time.sleep(512 / 16000)
end = time.time() + 30
while not heard and time.time() < end: time.sleep(.05)
print("heard:", heard); sys.stdout.flush(); os._exit(0 if any("dive" in t.lower() for t in heard) else 1)
