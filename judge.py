"""Who was that for? People turn to someone else in the middle of using Dive, without telling it. This asks a model that one small question.

It only runs for words that could be for Dive but do not carry its name: during a task and for a few seconds after one. Everything else
is decided on this PC, see intent.py. Nothing that depends on the answer runs before it is there.
"""
import re, threading, time

PROMPT = """You overhear one person at their Windows PC. They have a voice assistant called Dive, and they also talk to people: in the room, on a call, on a stream, on the phone. \
They do not say when they switch. Decide who their newest words are for.

Dive can only do things on this PC: open apps, sites and files, click, type, fill fields, scroll, play media, move windows, change settings, search, and answer questions about what is on the screen.

Reply "dive" if the words tell Dive to do something it can do on this PC, change, repeat, correct or add to what it was just asked, answer its question, give a day, number, name or choice that fits what the two were just working out, argue with what it just said, tell it how to behave, or ask it something about the screen or the PC.
Reply "other" if they are for a person, or only a remark, a reaction, a laugh, thanks, or thinking out loud. In particular:
- requests only a person can carry out: doors, food, driving, calling back, coming over, bringing or passing things, "send me that later"
- talk about people, plans, feelings, games, or what somebody said, and questions about those
- names, "bro", "dude", "babe", "mom", "guys", "you" as a person with a life
- praise, and comments about Dive or about what just happened on the screen, such as "it just opened by itself" or "this thing is fast"
- answers to somebody else's question, such as "maybe around seven"
Being phrased as an instruction proves nothing. Look at the whole sentence and picture the scene: if the rest of it is about a body, a room, the weather, an object or a person's life, \
a verb like open, close, play, turn, move or save means the real thing, as in "open the door", "shut the window I'm cold", "play nice", "check this out", "tell me about it" or "go on then". \
But passing on a message with a chat open, as in "tell him I'm running late", is for Dive.
Short words that only make sense as a change to Dive's last task are for Dive: "the other one", "a bit lower", "no, Friday", "again", "now the second one".
The words come from a speech recogniser and may be slightly wrong.
Reply with exactly one word: dive or other."""

# Their answer to "may I do this?", when it is not a plain yes or no. Those are understood on this PC, see approval() in intent.py
ALLOWED = """A voice assistant on a PC has stopped before a risky step and asks its user to allow it. You get the question and what a microphone heard next. Decide what they meant. Reply with one line:
yes   they clearly allow exactly this step, in whatever words
no   they do not want it, or not now
change   they want something else or something different first: another text, person, item or time, or an extra step. Also "yes, but ..." when the step has to be different
answer: ...   they ask something about the step. Answer in at most 14 words, only from what you are given. If you cannot know it, say so
other   it is not about the question: talk with somebody else, a remark, a video playing nearby
Nothing may happen that they did not clearly allow: when you are between yes and anything else, do not reply yes. The words come from a speech recogniser and may be slightly wrong."""

LONGEST = 1.6  # seconds; after that the local rules decide


def question(words, told=(), running=False, asked="", window="", names=(), aside=False, call=False, since=None, called=None, everyday=False):
    """Everything that helps to tell, as text. told: the last things they said to Dive, oldest first."""
    out = [f"Last told to Dive: {list(told)[-3:]}" if told else "Nothing was told to Dive yet."]
    if running:
        out.append("Dive is still working on the last of those.")
    elif since is not None:
        out.append(f"Dive finished it {max(0, since):.0f} s ago.")
    if asked:
        out.append(f"Dive then asked them: {asked!r}")
    if window:
        out.append(f"Window in front: {window[:80]!r}")
    if names:
        out.append(f"Some things in it: {list(names)[:24]}")
    if call:
        out.append("Another app is using the microphone now, so they are probably on a call with someone.")
    if aside:
        out.append("Since then they were talking to somebody else.")
    if called:
        out.append(f"They call Dive {called!r}." + (" The newest words begin with that, but it is an ordinary word too: they may just be talking about one." if everyday else ""))
    return "\n".join(out + [f"Newest words: {words!r}"])


def asked(reason, code, command, words, call=False):
    """The question for ALLOWED."""
    return "\n".join([f"They had told the assistant: {command!r}", f"The assistant asks to allow: {reason!r}"] + ([f"It is this script:\n{code[:2500]}"] if code else [])
                     + (["They are on a call with someone, so words may be for that person."] if call else []) + [f"Heard next: {words!r}"])


def reply(text):
    """("yes" | "no" | "change" | "answer" | "other", what to tell them), or None when it makes no sense."""
    line = text.strip().split("\n")[0].strip()
    m = re.match(r"\W*(yes|no|change|answer|other)\b\W*(.*)$", line, re.I)
    return (m[1].lower(), m[2].strip()[:160]) if m else None


class Judge:
    """ask(key, text) starts a question; answer(key) waits for it. make(text) gets the model's reply, see Agent.who_for. told(words, answer) hears every answer."""

    def __init__(self, make, told=lambda words, verdict: None, read=None):
        self.make, self.told, self.lock, self.asked, self.read = make, told, threading.Lock(), {}, read or verdict

    def ask(self, words, text):
        with self.lock:
            key = plain(words)
            if key in self.asked:
                return
            for old in [k for k, v in self.asked.items() if time.time() - v[2] > 30]:
                del self.asked[old]
            self.asked[key] = box = [threading.Event(), None, time.time()]
        threading.Thread(target=self._ask, args=(words, text, box), daemon=True).start()

    def _ask(self, words, text, box):
        try:
            box[1] = self.read(self.make(text))
        except Exception:  # no key, no network, too slow: the local rules decide
            pass
        box[0].set()
        self.told(words, box[1])

    def answer(self, words, wait=LONGEST):
        """True for Dive, False for someone else, None when there is no answer in time."""
        box = self.asked.get(plain(words))
        if not box:
            return None
        box[0].wait(max(0, box[2] + wait - time.time()))
        return box[1]

    def busy(self, words):
        """Asked, and not answered yet."""
        box = self.asked.get(plain(words))
        return bool(box and not box[0].is_set())

    def forget(self):
        with self.lock:
            self.asked = {}


def plain(words):
    return re.sub(r"\W+", " ", words.lower()).strip()


def verdict(reply):
    m = re.search(r"\b(dive|other)\b", reply.lower())
    return None if not m else m[1] == "dive"


def on_a_call():
    """Whether another app is recording right now, as Windows itself keeps track of it for the microphone sign in the taskbar."""
    import winreg
    base = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"

    def apps(path):
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path) as k:
                for i in range(winreg.QueryInfoKey(k)[0]):
                    yield winreg.EnumKey(k, i)
        except OSError:
            return
    for path, name in [(base, n) for n in apps(base)] + [(base + r"\NonPackaged", n) for n in apps(base + r"\NonPackaged")]:
        if name == "NonPackaged" or re.search(r"python(w)?\.exe$|dive", name, re.I):
            continue
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path + "\\" + name) as k:
                if winreg.QueryValueEx(k, "LastUsedTimeStart")[0] and not winreg.QueryValueEx(k, "LastUsedTimeStop")[0]:
                    return True
        except OSError:
            pass
    return False
