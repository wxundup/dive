"""Answers to "may I do this?", spoken by two Windows voices, through the real speech models and the real rules. The microphone stays closed and nothing runs.
allow_real.py [part=1/2]        The clips are made once, in data the test folder of Windows, by tests/say.ps1."""
import json, os, subprocess, sys, tempfile, threading, time, wave
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE); sys.path.insert(0, ROOT)
import numpy as np
import core as C
MAIL, SCRIPT = ("Send “I can come on Friday” in @Mira - Discord?", ""), ("Run this script? Moves the photos from Downloads to Pictures", "Get-ChildItem $Downloads -Filter *.jpg | Move-Item -Destination $Pictures")
# what is said, what is asked, what has to come of it: yes, no, change (goes to the agent as a correction), answer (told, still asking), other (still asking)
CASES = [("Yes.", MAIL, "yes"), ("Yeah, go for it.", MAIL, "yes"), ("Yep, that's fine, send it.", MAIL, "yes"), ("Sure, go ahead.", SCRIPT, "yes"), ("Allow it.", SCRIPT, "yes"), ("I approve.", SCRIPT, "yes"), ("Accept.", SCRIPT, "yes"), ("Okay, run the script.", SCRIPT, "yes"),
         ("No.", MAIL, "no"), ("Nah, don't send that.", MAIL, "no"), ("Deny.", SCRIPT, "no"), ("Reject that.", SCRIPT, "no"), ("Cancel.", MAIL, "no"), ("No thanks, not now.", SCRIPT, "no"), ("Please don't.", MAIL, "no"),
         ("No, make it Saturday.", MAIL, "change"), ("Yes, but put them in the desktop folder instead.", SCRIPT, "change"), ("Send it to Dana instead.", MAIL, "change"),
         ("Who is that going to?", MAIL, "answer"), ("Wait, what does this script do?", SCRIPT, "answer"),
         ("I think that one is totally safe, you have my blessing.", SCRIPT, "yes"), ("I'm not comfortable with that one.", SCRIPT, "no"),
         ("Did you see the game last night?", MAIL, "other"), ("Dinner is ready in ten minutes.", SCRIPT, "other"), ("Hold on, let me read it.", SCRIPT, "later")]
i, of = map(int, next((a[5:] for a in sys.argv if a.startswith("part=")), "1/1").split("/")); clips = os.path.join(tempfile.gettempdir(), "dive_allow_clips"); lines = "\n".join(c[0] for c in CASES)
if not os.path.exists(clips + "/ready") or open(clips + "/ready", encoding="utf-8").read() != lines:
    os.makedirs(clips, exist_ok=True); open(clips + "/list.txt", "w", encoding="utf-8").write(lines)
    subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(HERE, "say.ps1"), clips + "/list.txt", clips], check=True); open(clips + "/ready", "w", encoding="utf-8").write(lines)
if "clips" in sys.argv: sys.exit()
folder = tempfile.mkdtemp(prefix="dive_allow_"); json.dump({"model": "haiku", "mode": "key"}, open(folder + "/config.json", "w"))  # push to talk, the strictest way of listening
events, opened, sent = [], [], []; core = C.Core(lambda m: events.append((time.time(), m)), folder=folder); core.ears.listen(False); core.ears.listen = opened.append; C.judge.on_a_call = lambda: False; core._down = lambda vk: False
core.submit = lambda text, **k: (sent.append(text), core.agent.hands.stop.set()); core.agent.ready_to_ask(); core.agent.judges[0].warm.wait(30); ok, times = 0, []
def play(path):
    f = wave.open(path); a = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768; loud = np.nonzero(abs(a) > .01)[0]; a = np.concatenate([np.zeros(1600, np.float32), a[loud[0]: loud[-1] + 400]]); end = time.time() + len(a) / 16000; a = np.concatenate([a, np.zeros(32000, np.float32)])
    for k in range(0, len(a) - 512, 512): core.ears._audio.append(a[k:k + 512]); core.ears._wake.set(); time.sleep(max(0, end - (len(a) - 32000 - k - 512) / 16000 - time.time()))
    return end
todo = [(k, c, v) for k, c in enumerate(CASES) for v in ("David", "Zira")]
for k, (say, about, want), voice in todo[i - 1::of]:
    got, at = [], []; sent.clear(); events.clear(); core.running, core.command = True, "tell Mira I can come on Friday" if about is MAIL else "move my photos to Pictures"; core.agent.hands.stop.clear(); core.agent.hands.expected = None
    t = threading.Thread(target=lambda: (got.append(core.confirm(*about)), at.append(time.time()))); t.start(); time.sleep(.4)
    last = play(f"{clips}/{k}-{voice}.wav"); t.join(1.8 if want in ("yes", "no", "change") else .2)
    while core.weighing: time.sleep(.02)
    note = core.state["text"], core.state["hint"]; heard = next((m["heard"] for _, m in reversed(events) if m.get("heard")), "")
    came = "change" if sent else ("yes" if got[0] else "no") if got else "later" if "time" in note[1] else "answer" if note[1] not in ("Say yes or no, or what to change",) else "other"
    if t.is_alive(): core.answered = False; t.join(3)
    core.running = False; won = came == want; ok += won; at and won and times.append(at[0] - last); at and won and want in ("yes", "no") and None
    print(f"{'PASS' if won else 'FAIL'} {voice:5} {say!r} heard {heard!r} -> {came}" + (f" {at[0] - last:.2f} s" if at and want in ("yes", "no", "change") else "") + (f" “{note[1]}”" if want == "answer" else ""), flush=True)
print(f"{ok}/{len(todo[i - 1::of])} right | from the last word to the answer: median {sorted(times)[len(times) // 2]:.2f} s | the microphone opened for each question and closed after it: {opened[:2] == [True, False] and opened.count(True) == opened.count(False)}"); sys.stdout.flush(); core.close(); os._exit(0)
