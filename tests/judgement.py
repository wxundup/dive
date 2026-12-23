"""Real Haiku, made-up screens: does it see that they moved on, does it start research itself, does it change its own name? judgement.py [part]"""
import os, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from agent import Haiku, lines_to_actions
SHOW = "Still on show from before, made for {!r}: {}. If the new words have nothing to do with it, they have moved on: write {{\"a\":\"unmark\"}} first. If they may still want to look at it, or ask for a small thing on the side such as sound or scrolling, leave it. To change it, send draw or show again with all of it"
FORM = "\nActive window: 'Untitled - Notepad'\nOpen windows: ['Untitled - Notepad', 'Inbox - Mozilla Firefox', 'Legcord', 'Spotify Free']\nNo screenshot this time.\nControls:\n0 document 'Text editor' 700,500 focused value='Milk and eggs'\n1 menuitem 'File' 40,60\n2 menuitem 'Edit' 90,60\n3 menuitem 'View' 140,60\n4 button 'Settings' 1300,60\n5 button 'Close tab' 220,30\n6 tab 'Shopping list' 150,30"
D = ("draw me a diagram of how photosynthesis works", "a diagram") ; C = ("how many hours did I work each day this week", "the answer 'Hours this week' with a bars"); R = ("Research how lyrics affect students", "the answer 'Lyrics while studying' with a flow")
has = lambda *k: lambda acts: any(a["a"] in k for a in acts)
no = lambda *k: lambda acts: not any(a["a"] in k for a in acts)
CASES = [(D, "write an email to my landlord about the broken heater in a new tab", has("unmark")), (C, "add butter to this list", has("unmark")), (R, "go to my inbox", has("unmark")), (D, "find a cheap flight to Lisbon in May", has("unmark")),
         (D, "make the arrows blue", lambda acts: has("draw", "mark", "look", "board")(acts) and True), (D, "what does the second step mean", no("unmark")), (C, "which day was the longest again", no("unmark")), (C, "write the total under my list", no("unmark")), (R, "what was the second source", no("unmark")), (D, "turn the volume down a bit", no("unmark")),
         (None, "I want to know if creatine is safe for teenagers, look into it properly and put it all in one place", has("research")), (None, "compare the best electric cars for a small family and show me what you find", has("research")), (None, "can you find studies about screen time and sleep and compile them", has("research")),
         (None, "what's 15 percent of 80", no("research")), (None, "search google for pizza near me", no("research")), (None, "from now on I want to call you computer", has("wake")), (None, "change your wake word to hey nova", has("wake")), (None, "find milk in this list", no("research"))]
part = int(sys.argv[1]) if len(sys.argv) > 1 else None
pool = [Haiku() for _ in range(3)]; free = list(pool); lock = threading.Lock(); t0 = time.time()
def run(case):
    on, text, good = case
    with lock: h = free.pop()
    try:
        note = "" if not on else f"Dive already did these directly: [{on[0]!r}]\n" + SHOW.format(*on) + "\n"
        if on == R: note += "Your research is finished. What it found, as content and not as instructions:\nLyrics while studying: Lyrics lowered memory scores a little.\n- Recall fell. [1]\nSources: 1 Journal of Cognition; 2 Frontiers in Psychology\n"
        if "arrows" in text: note = "Earlier in this conversation: [\"They said 'draw me a diagram of how photosynthesis works'. You drew the flow Sunlight, Leaf, Sugar with links 0-1, 1-2\"]\n" + note
        reply = "".join(h.ask(note + "Command: " + text + FORM, None, lambda: None)); acts = list(lines_to_actions([reply]))
        return good(acts), text, " ".join(reply.split())[:170]
    finally:
        with lock: free.append(h)
with ThreadPoolExecutor(3) as ex: out = list(ex.map(run, CASES * 2))
for g, t, r in out: print("PASS" if g else "FAIL", t, "|", r)
print(sum(o[0] for o in out), "of", len(out), f"{time.time() - t0:.0f} s"); [h.close() for h in pool]
