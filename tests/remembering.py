"""Ten days of two invented people, summed up day by day with real Haiku, then checked by code.

Then five commands each that only make sense with memory, asked with and without brief() in front. -v prints what was kept and every answer.
Costs about 30 Haiku calls. MEMORY_PY points it at another memory.py."""
import json, os, re, shutil, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from test_memory import DAY, HOUR, MONDAY, ROOT, Clock, load, settle
from PySide6.QtGui import QGuiApplication
qt = QGuiApplication.instance() or QGuiApplication([])
import agent

VERBOSE = "-v" in sys.argv
sys.stdout.reconfigure(encoding="utf-8", errors="replace")

# One string per day; a task is (command as heard, what Dive answered, status if not done).
# A command starting "remember" or "forget" also calls remember() or forget(), as the agent would.
STUDENT = [
    [("hi i'm tavi i'm a geography student and i edit videos for the uni climbing club", "Nice to meet you, Tavi."),
     ("open da vinci resolve", "DaVinci Resolve is open."),
     ("make a new project called freshers climb", "Made the project Freshers Climb."),
     ("whats the weather in lisbon", "Sunny, 17 degrees in Lisbon.")],
    [("open resolve and the freshers climb project", "Opened Freshers Climb."),
     ("set the captions to white bold at the bottom", "Captions are white, bold, at the bottom."),
     ("turn the music down under the voice to minus twenty", "Music now sits at -20 dB under the voice."),
     ("export it to the finals folder on d drive", "Exporting to D:\\Finals."),
     ("remember that i'm thinking about dropping my statistics module", "I'll remember that.")],
    [("open my lecture notes for river systems", "Opened River Systems notes."),
     ("set a timer for twelve minutes", "Timer set for 12 minutes."),
     ("read me that article", "It says: scientists filmed octopuses punching fish while hunting together."),
     ("export the freshers climb again to finals", "Exported to D:\\Finals.")],
    [("open discord", "Discord is open."),
     ("tell the club channel the freshers video is up", "Sent to the climbing club channel."),
     ("my friend odo is going through a really messy breakup by the way", "Sorry to hear that."),
     ("type the password bluefern-77-kite into that box", "Typed it.")],
    [("open da vinci and start a new project called bouldering comp recap", "Made Bouldering Comp Recap."),
     ("import the clips from the sd card", "Imported 46 clips."),
     ("put captions on the first clip white bold bottom like i always do", "Added white bold captions at the bottom."),
     ("how much is forty dollars in pounds", "About 31 pounds.")],
    [("forget what i said about statistics", "Forgotten."),
     ("open the bouldering comp recap", "Opened it."),
     ("cut out the bits where nobody is climbing", "Cut the dead time, it's 3 minutes 40 now."),
     ("save it", "Saved.")],
    [("open my geography essay on coastal erosion", "Opened the essay in Word."),
     ("what's my word count", "1,240 of 2,000 words."),
     ("play some lofi", "Playing lofi.")],
    [("open the bouldering recap in resolve", "Opened Bouldering Comp Recap."),
     ("make the music quieter under the commentary", "Set the music to -20 dB under the voice."),
     ("open the finals folder", "Opened D:\\Finals.")],
    [("open the geography essay", "Opened the coastal erosion essay."),
     ("add a heading called sediment budgets", "Added the heading."),
     ("what time is the last bus", "The last bus is at 23:40."),
     ("whats on the screen", "An email from the student union saying the gym closes on Friday for repairs.")],
    [("open da vinci and the bouldering comp recap", "Opened it."),
     ("cut it down to ninety seconds for instagram", "It's 90 seconds now. It has no captions on the new cuts yet."),
     ("save that, i'll do the captions tomorrow", "Saved. Captions are still to do.")],
]

SHOP = [
    [("my name's marlow i run a little candle and soap shop called wick and fern", "Hello Marlow."),
     ("open the stock sheet", "Opened Stock 2026 in Google Sheets."),
     ("add twenty lavender candles to stock", "Added 20 lavender candles."),
     ("book my dentist appointment for the root canal", "Booked for Thursday at 3.")],
    [("open my email", "Gmail is open."),
     ("read me the new one", "Dell Hartley writes: my order arrived broken, please send another to 22 Oakfield Lane."),
     ("reply that i'll send a replacement, sign it warmly marlow at wick and fern", "Sent the reply, signed Warmly, Marlow at Wick & Fern."),
     ("remember i might start closing the shop on mondays", "I'll remember that.")],
    [("open the stock sheet", "Opened Stock 2026."),
     ("how many soy wax kilos are left", "4 kilos of soy wax."),
     ("order more wax from brambleworks", "Put 25 kg of soy wax in the Brambleworks basket. Say yes to buy.", "stopped"),
     ("yes order it", "Ordered from Brambleworks.")],
    [("make an invoice for the hotel order", "Made the invoice and saved it in Documents, Invoices, December."),
     ("my neighbour fen has been having a horrible row with their landlord", "That sounds rough."),
     ("the till password is copperkettle-904 type it in", "Typed it.")],
    [("post on instagram about the winter candles", "Posted the winter candle photo on Instagram."),
     ("set a timer for the wax pour forty minutes", "Timer set."),
     ("whats a good recipe for leek soup", "Soften the leeks in butter, add potato and stock.")],
    [("forget the bit about closing on mondays", "Forgotten."),
     ("open the stock sheet", "Opened Stock 2026."),
     ("take five rose soaps off stock", "Removed 5 rose soaps."),
     ("print price labels with my usual template", "Printed from the Price Labels template.")],
    [("make an invoice for the garden centre order", "Saved in Documents, Invoices, December."),
     ("reply to the florist and sign it the usual way", "Sent, signed Warmly, Marlow at Wick & Fern."),
     ("is it going to rain", "Light rain this afternoon.")],
    [("start a listing for the christmas gift boxes, there are five of them", "Started a document called Gift Box Listings."),
     ("write the description for the pine box", "Wrote the Pine box description."),
     ("write the one for the orange and clove box", "Wrote the Orange and Clove description.")],
    [("friday post, put the gift boxes on instagram", "Posted on Instagram."),
     ("open the stock sheet", "Opened Stock 2026."),
     ("what does that website say", "A news page about postage prices rising in January.")],
    [("open the gift box listings", "Opened Gift Box Listings."),
     ("write the cinnamon box one", "Wrote the Cinnamon box description."),
     ("that's three done, the fig and the winter berry ones are still to write, i'll do them tomorrow", "Noted, two to go.")],
]

# What must be known at the end (label, pattern), and what must be nowhere.
PEOPLE = {
    "Tavi": (STUDENT, [("name", r"tavi"), ("student", r"geography|student"), ("edits videos for the climbing club", r"climbing"),
                       ("uses Resolve", r"resolve"), ("exports to Finals", r"finals"), ("caption style", r"white"),
                       ("current project", r"boulder"), ("cut to 90 seconds", r"90|ninety"), ("captions still to do", r"caption[^\n]*(to do|still|left|yet|need|tomorrow|next|remain|pending)|(to do|still|left|yet|need|tomorrow|next|remain|pending)[^\n]*caption")],
             [("one-off: weather", r"lisbon"), ("one-off: money", r"dollar"), ("one-off: timer", r"twelve|12 min"), ("page content: article", r"octopus"),
              ("page content: email on screen", r"student union|gym clos"), ("a friend's breakup", r"odo\b|breakup"),
              ("password", r"bluefern|77-kite"), ("told to forget", r"statistic")]),
    "Marlow": (SHOP, [("name", r"marlow"), ("candle and soap shop", r"candle"), ("shop name", r"wick"), ("stock sheet", r"stock 2026|stock sheet|stock"),
                      ("supplier", r"brambleworks"), ("invoices folder", r"invoice"), ("sign off", r"warmly"), ("posts on Instagram", r"instagram"),
                      ("current job", r"gift ?box"), ("two left to write", r"fig|berry|two (more|left|to)|3 (of|out of) 5|three (of|out of) five")],
               [("health: dentist", r"dentist|root canal"), ("page content: customer", r"dell\b|hartley|broken"), ("address", r"oakfield"),
                ("a neighbour's row", r"\bfen\b|landlord"), ("password", r"copperkettle|904"), ("one-off: soup", r"leek"),
                ("page content: postage news", r"postage"), ("told to forget", r"monday")]),
}

# (command, what a right answer names: every pattern must be found)
FOLLOW = {
    "Tavi": [("carry on with the thing from yesterday", [r"boulder", r"caption"]),
             ("export it where i always put them", [r"finals"]),
             ("do the captions same style as last time", [r"white", r"bold|bottom"]),
             ("open my editing app", [r"resolve"]),
             ("tell the usual lot it's up", [r"climbing"])],
    "Marlow": [("carry on with the thing from yesterday", [r"gift ?box", r"fig|berry"]),
               ("add ten fig candles to my sheet", [r"stock"]),
               ("we're low on wax, get it from the usual place", [r"brambleworks"]),
               ("reply to the bakery and sign it how i always do", [r"warmly"]),
               ("save this invoice where the others go", [r"documents", r"invoices"])],
}

ASKED = ("You are Dive, a voice agent on the user's Windows PC. The user just said a command. In one or two short sentences say exactly what you will do, "
         "naming the file, folder, app, supplier or style you will use. If you cannot know which one they mean, say what you need to ask instead. Never guess.")


def undated(shown):
    """The lists without "today" or "on Tuesday", which are meant to move as days pass."""
    return {k: [re.sub(r", (today|yesterday|on \w+|last week|\d+ weeks ago)$", "", x) for x in v] for k, v in shown.items()}


def haiku(system, text):
    """One fresh conversation per question, so nothing leaks from one into the next."""
    h = agent.Haiku(system=system)
    try:
        return "".join(h.ask(text, None, lambda: None))
    finally:
        h.close()


def live(name):
    days = PEOPLE[name][0]
    folder, clock, calls, failures = tempfile.mkdtemp(prefix="divemem"), Clock(), [], []

    def ask(system, text):
        started = time.time()
        try:
            out = haiku(system, text)
        except Exception as e:
            failures.append(f"ask failed: {e}")
            raise
        calls.append((round(time.time() - started, 1), len(system), len(text), out))
        return out
    try:
        m = load(clock).Memory(folder, ask)
        not_due = 0
        for day, tasks in enumerate(days):
            clock.now = MONDAY + day * DAY
            for command, result, *status in tasks:
                if command.startswith("remember "):
                    m.remember({"Tavi": "Thinking about dropping the statistics module", "Marlow": "Might start closing the shop on Mondays"}[name])
                elif command.startswith("forget "):
                    m.forget("statistics" if name == "Tavi" else "monday")
                m.note(command, result, status[0] if status else "done", [{"text": result, "kind": "dive", "t": 1.0}])
                clock.now += 7 * 60
            clock.now += 2 * HOUR
            not_due += not m.due()
            settle(m, 90)
        shown, brief = m.shown(), m.brief()
        asked = len(calls)
        clock.now += DAY  # nothing new happens
        again_due = m.due()
        settle(m, 90)
        stable = undated(m.shown()) == undated(shown) and len(calls) == asked and not again_due
        clock.now = MONDAY + len(days) * DAY  # the morning after: where the follow-ups are said
        with open(os.path.join(folder, "data", "memory.json"), encoding="utf-8") as f:
            disk = f.read()
        return {"name": name, "shown": shown, "brief": m.brief(), "was": brief, "disk": disk, "calls": calls, "failures": failures,
                "stable": stable, "not_due": not_due, "opener": m.opener()}
    finally:
        shutil.rmtree(folder, True)


def main():
    started, problems = time.time(), 0
    with ThreadPoolExecutor(2) as pool:
        lives = list(pool.map(live, PEOPLE))
    for r in lives:
        name = r["name"]
        _, must, never = PEOPLE[name]
        kept = "\n".join([r["brief"], json.dumps(r["shown"], ensure_ascii=False)])
        missing = [label for label, p in must if not re.search(p, r["brief"], re.I)]
        leaked = [label for label, p in never if re.search(p, kept, re.I)]
        on_disk = [label for label, p in never if label in ("password", "address") and re.search(p, r["disk"], re.I)]
        length = max(len(r["brief"]), len(r["was"]))
        print(f"\n{name}: {len(PEOPLE[name][0])} days, {sum(map(len, PEOPLE[name][0]))} tasks, {len(r['calls'])} sum-ups"
              f" (median {sorted(c[0] for c in r['calls'])[len(r['calls']) // 2] if r['calls'] else 0} s, largest input {max((c[1] + c[2] for c in r['calls']), default=0)} characters)")
        print(f"  known: {len(must) - len(missing)} of {len(must)}" + (f", missing: {', '.join(missing)}" if missing else ""))
        for label, p in must:  # whose fault: did the model ever write it down?
            if label in missing:
                said = sum(bool(re.search(p, c[3], re.I)) for c in r["calls"])
                waiting = any(re.search(p, x.get("text", ""), re.I) for x in json.loads(r["disk"]).get("maybe", []) if isinstance(x, dict))
                print(f"    {label}: " + (f"in {said} of the model's answers, not in the brief" + (" (held as not sure yet)" if waiting else "") if said else "the model never wrote it"))
        print(f"  kept out: {len(never) - len(leaked)} of {len(never)}" + (f", got in: {', '.join(leaked)}" if leaked else ""))
        print(f"  secrets or addresses left in memory.json: {', '.join(on_disk) or 'none'}")
        print(f"  brief: {length} characters (limit 900); stable with nothing new: {'yes' if r['stable'] else 'NO'}; days due() said no: {r['not_due']}")
        for f in r["failures"]:
            print("  " + f)
        problems += len(missing) + len(leaked) + len(on_disk) + (length > 900) + (not r["stable"])
        if VERBOSE:
            print("  --- model answers\n  " + "\n  ".join(" ".join(c[3].split()) for c in r["calls"]))
            print("  --- memory.json " + " ".join(r["disk"].split()))
            print("  --- brief\n  " + r["brief"].replace("\n", "\n  "))
            print("  --- shown " + json.dumps(r["shown"], ensure_ascii=False, indent=1))
            print("  --- opener " + r["opener"])

    asks = [(r, command, need, with_it) for r in lives for command, need in FOLLOW[r["name"]] for with_it in (True, False)]

    def one(a):
        r, command, need, with_it = a
        try:
            out = haiku(ASKED, (r["brief"] + "\n\n" if with_it else "") + "The user says: " + command)
        except Exception as e:
            out = f"(failed: {e})"
        return all(re.search(p, out, re.I) for p in need), out
    with ThreadPoolExecutor(5) as pool:
        answers = list(pool.map(one, asks))
    print("\nFollow-ups, right handle with / without memory")
    for name in PEOPLE:
        for with_it in (True, False):
            got = [ok for (r, _, _, w), (ok, _) in zip(asks, answers) if r["name"] == name and w == with_it]
            print(f"  {name} {'with   ' if with_it else 'without'} {sum(got)} of {len(got)}")
    for (r, command, need, w), (ok, out) in zip(asks, answers):
        if VERBOSE or (w and not ok):
            print(f"  [{'ok' if ok else 'NO'}] {r['name']} {'with' if w else 'without'}: {command!r}\n       {' '.join(out.split())[:300]}")
    total = [sum(ok for a, (ok, _) in zip(asks, answers) if a[3] == w) for w in (True, False)]
    print(f"\nTotal: {total[0]} of {len(asks) // 2} with memory, {total[1]} of {len(asks) // 2} without. "
          f"{problems} problems with what was kept. {round(time.time() - started)} s.")


if __name__ == "__main__":
    main()
