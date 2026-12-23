"""Who was that for? Scores the small question in judge.py on invented talk. python judging.py glm|luna|deepseek|haiku [new] [-v]"""
import os, sys, time
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import agent, cloud, judge
FORM = dict(told=["set the home city to Porto"], window="Address book", names=["Name", "Home city", "Work city", "Newsletter", "Save"], since=3)
CHAT = dict(told=["open the chat with Mira"], window="Mira - Discord", names=["kingfisher_", "Mira", "general", "build-log", "Message Mira"], since=2)
MUSIC = dict(told=["play something by Nils Frahm"], window="Says - Nils Frahm - Spotify", names=["Pause", "Next", "Shuffle", "Your Library", "Search"], since=4)
NOTE = dict(told=["open notepad and write a shopping list with milk and eggs"], window="Untitled - Notepad", names=["Text editor", "Add New Tab", "File"], running=True)
WEB = dict(told=["look up train times to Utrecht"], window="trains utrecht - Google Search - Firefox", names=["Search", "All", "Images", "Maps", "First result"], since=5)
ASK = dict(told=["open the report"], asked="Which one, the draft or the final report?", window="Reports - File Explorer", names=["report-draft.docx", "report-final.docx", "budget.xlsx"], since=2)
OLD = [
 (FORM, "dive", "and the work city is Braga|no Lisbon|do the same for the other one|now save it|what's in the name field|clear that again|actually undo that|turn on the newsletter too|wait not that one the one below it"),
 (FORM, "other", "make sure you bring your charger|yeah she moved there last year|open the door it's my sister|what time are you getting home|can you turn the heating down a bit|this is so much faster than typing|okay cool thanks|no way did he really say that|put your shoes by the door please|and then we drove all the way back"),
 (CHAT, "dive", "tell her I'll be ten minutes late|scroll up a bit|open the build log instead|read me the last message|type sounds good but don't send it"),
 (CHAT, "other", "send me that later I'll look at it tonight|hey josh open your discord real quick|she's been so quiet lately|check your phone I sent you the address|tell me about it I was up until three|did you see the game last night|I can hear you now can you hear me|call me when you get there"),
 (MUSIC, "dive", "next one|louder|skip this|a bit quieter please|put it on shuffle|play the album from the start"),
 (MUSIC, "other", "oh I love this song|play fair you two|turn left at the lights|I saw him live in Berlin once|stop hitting your brother|go on then what did she say"),
 (NOTE, "dive", "no make it oat milk|and bread|also add two bananas|stop writing and open a new page|put the eggs first"),
 (NOTE, "other", "hang on mom I'll be down in five minutes|wait what did he actually say that to her|yeah I'm just testing something on my computer|no no you go first|sorry I was on mute|look at it go that's insane|can you pass me the salt"),
 (WEB, "dive", "click the first one|go back|make that Rotterdam|how long does it take|open that in a new tab|when does the first one leave"),
 (WEB, "other", "are you coming with us or not|get your coat we're leaving in ten|I don't know maybe around six|the trains are always late here|shut up no you didn't|let me check with my dad first"),
 (ASK, "dive", "the final one|draft|both please|the first|neither open the budget"),
 (ASK, "other", "hold on babe I'm coming|yeah it's asking me something|he said the final is on tuesday|give me a second I'm on the phone"),
 ({**CHAT, "aside": True}, "dive", "now open general|search for the link he sent|close discord"),
 ({**CHAT, "aside": True}, "other", "open it and tell me what it says on the box|and what did your boss say|close the window it's freezing"),
]
NEW = [  # written after the instructions were final, and not used to change them
 (FORM, "dive", "swap the two cities|home street should be Long Lane|uncheck that|wrong field it goes in name|do that once more"),
 (FORM, "other", "set the table would you|add me on there as well mate|I'll fill you in tomorrow|that's not even how you spell it bro|save me a slice|write that down on the fridge"),
 (MUSIC, "dive", "go back one|play that again|mute it|what's this song called|turn it off"),
 (MUSIC, "other", "play outside for a bit|this was playing at the wedding|turn around let me see|skip dinner if you're not hungry|who's picking up the kids"),
 (NOTE, "dive", "not a shopping list a to do list|make it a numbered list|three eggs not two|then save it to the desktop"),
 (NOTE, "other", "no I said tuesday mom|don't touch that it's hot|write to me when you land|stop it both of you|I'm talking to my computer yeah"),
 (WEB, "dive", "show me the map|the one from central station|new tab|search for buses instead"),
 (WEB, "other", "show me your hands|look who finally showed up|find your sister and tell her dinner's ready|you should have seen his face|move over I can't see"),
 (ASK, "dive", "the one I changed last|final|never mind close the folder"),
 (ASK, "other", "it's the draft tonight right are you watching|one sec mom|who's at the door"),
]
if __name__ == "__main__":
    name = sys.argv[1]; items = [(c, who, w) for c, who, ws in (NEW if "new" in sys.argv else OLD) for w in ws.split("|")]
    if name == "haiku": brains = [agent.Haiku(system=judge.PROMPT) for _ in range(3)]; [b.warm.wait(30) for b in brains]
    else: brains = [cloud.Cloud(judge.PROMPT, name) for _ in range(6)]
    def lane(k):
        out, b = [], brains[k]
        for c, who, w in items[k::len(brains)]:
            t = time.time()
            if name != "haiku": b.history = []
            try: said = judge.verdict("".join(b.ask(judge.question(w, **c), None, lambda: None)))
            except RuntimeError as e: said = None; print("ERROR", e)
            out.append((who, w, said, time.time() - t))
        return out
    with ThreadPoolExecutor(len(brains)) as pool: got = [x for r in pool.map(lane, range(len(brains))) for x in r]
    for who, w, said, t in got:
        if (who == "dive") != said: print(f"  wrong: {w!r} is for {who}")
    ok = lambda who: f"{sum((g[2] is True) == (who == 'dive') and g[2] is not None for g in got if g[0] == who)}/{sum(g[0] == who for g in got)}"
    ts = sorted(g[3] for g in got); print(f"{name}: for Dive {ok('dive')}, for someone else {ok('other')} | median {ts[len(ts) // 2]:.2f} s, 95% {ts[int(len(ts) * .95)]:.2f} s | ${sum(getattr(b, 'cost', 0) for b in brains):.4f}"); sys.stdout.flush()
    [b.close() for b in brains]; os._exit(0)
