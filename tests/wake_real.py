"""Wake phrases through the real speech models: computer voices say each phrase with a command, and sentences that only contain the words. Nothing is recorded or sent."""
import os, subprocess, sys, tempfile, time, wave
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import numpy as np
import wake
from ears import Ears
from intent import hailed, silence_needed
HERE = os.path.dirname(os.path.abspath(__file__))
YES = [("Hey Jarvis", "open Notepad"), ("Hey Jarvis", "what is the weather like tomorrow"), ("Invoking Computer", "open Notepad"), ("Invoking Computer", "research why cats purr"), ("Assistant", "open the calculator"), ("Assistant", "what does this say"),
       ("Computer", "scroll down"), ("Computer", "draw a diagram of how a mail is sent"), ("Zorblax", "open Notepad"), ("Zorblax", "play some jazz"), ("Marzipan", "close this tab"), ("Quixote", "open Notepad"), ("Hey Nova", "find my last invoice"), ("Hey Dive", "open Notepad")]
NO = [("Hey Jarvis", "Hey Travis, how was your weekend"), ("Hey Jarvis", "The service at the harvest festival was great"), ("Assistant", "The assistant manager called me yesterday"), ("Assistant", "Assistant coaches get paid a lot less"), ("Computer", "My computer is really slow today"),
      ("Computer", "Computer science is my favorite class"), ("Computer", "I bought a new computer. It was expensive"), ("Marzipan", "I ate too much marzipan last night"), ("Hey Nova", "Hey Noah, are you coming over"), ("Invoking Computer", "He was invoking the law"), ("Zorblax", "So the blacks and the whites go in separate piles")]
folder = tempfile.mkdtemp(); lines = [f"{p}, {c}." for p, c in YES] + [t + "." for _, t in NO]
open(os.path.join(folder, "list.txt"), "w", encoding="utf-8").write("\n".join(lines))
subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(HERE, "say.ps1"), os.path.join(folder, "list.txt"), folder], check=True)
heard = []; ears = Ears(on_heard=lambda t, f: heard.append(t), on_pause=lambda t, f: silence_needed(t))
ears.hints = wake.hints; ears.worth = lambda t, f: wake.maybe(t) or hailed(t)[0] > 0
def play(n, voice):
    f = wave.open(os.path.join(folder, f"{n}-{voice}.wav")); a = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768
    a = np.concatenate([np.zeros(8000, np.float32), a, np.zeros(26000, np.float32)]); heard.clear()
    for i in range(0, len(a) - 512, 512): ears.process(a[i:i + 512])
    return " ".join(heard)
learn = "learn" in sys.argv; bad = 0; t0 = time.time()
for n, (phrase, rest) in enumerate(YES + NO):
    want = n < len(YES)
    for voice in ("David", "Zira"):
        wake.use([{"say": phrase, "heard": []}]); text = play(n, voice); sure, words = hailed(text)
        good = sure == 2 if want else sure < 2
        if want and not good and learn:  # as Settings does it: hear the phrase, keep how it was written
            form = " ".join(wake.words(text)[:-len(rest.split())]); wake.use([{"say": phrase, "heard": [form]}]); good = hailed(play(n, voice))[0] == 2; text += f"  (learned {form!r})"
        bad += not good; print("PASS" if good else "FAIL", phrase, voice, "|", text, "|", sure, words if want else "", flush=True)
print(f"{(len(YES) + len(NO)) * 2 - bad} of {(len(YES) + len(NO)) * 2} right, {time.time() - t0:.0f} s")
