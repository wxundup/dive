"""Connects listening, the agent and the interface. Knows nothing about how things look."""
import ctypes, difflib, json, os, re, threading, time, webbrowser

import win32api, win32gui

import chatgpt, claude, cloud, decide as deciding, judge, keystore, persona, plain, quiet, research, signin, wake
from agent import CLAUDES, IGNORED, Agent, describe, fast_actions, has_claude
from hands import Stopped
from memory import Memory
from repair import mend, note, takes_back
from intent import requests, someone_else, ADDS, CHANGE, COMMAND, FIX, FIX_COMING, PLAINLY, STOP, approval, decide, instructs, interrupts, hailed, silence_needed, step_end, strip_wake, unfinished

HERE = os.path.dirname(os.path.abspath(__file__))
KEY_CODES = {"right ctrl": 0xA3, "right alt": 0xA5, "right shift": 0xA1, "caps lock": 0x14, "f8": 0x77, "f9": 0x78, "f10": 0x79}
DEFAULTS = {"mode": "wake", "wake": wake.DEFAULT, "talk_key": "right ctrl", "microphone": None, "idle_mark": True, "model": "haiku", "chatgpt_model": None, "fast": False, "background_model": "opus", "decider": "free", "memory": True, "look": {"coat": "apricot", "ears": "paddle", "wear": "none"}}
MODELS = (*CLAUDES, "chatgpt", *cloud.MODELS, "nemotron")
BEHIND = ("opus", "sonnet", "auto")  # who works in the background
DECIDERS = {"free": deciding.FREE, "jev": deciding.JEV, "off": None}
CHEAP = next(iter(cloud.MODELS))  # the best of the paid ones
PAGES = {"usage": signin.USAGE, "key": "https://openrouter.ai/settings/keys"}
CONTINUES = 1.8  # seconds in which more speech continues the last command
ONE_WORD = .75  # seconds of quiet after a bare "yes" or "no" to a risky step, because it may go on: "yes, but put them in the other folder"
THEN = re.compile(r"^(?:and )?(?:then|after that|also)\b", re.I)  # straight after a command, this goes on with it
TAP = .35  # seconds; a shorter press of the talk key allows what Dive asks
CARRY = 3  # seconds a loose end such as "open the" waits for the rest
TEACH, TEACH_FOR = 3, 25  # how often a new phrase is said to learn it, and how many seconds that may take
TO_ALLOW, TO_READ = 30, 120  # seconds they have to allow a risky step, and one with a script to read. After that it counts as no
AFTER_TASK, AFTER_QUESTION, AFTER_NAME = 15, 25, 8  # seconds in which the name is not needed again
KEEP = 200
NEW_TALK = 1800  # seconds without a task after which being called by name may bring up what was left open
CERTAIN = .88  # how sure the decision model has to be about who the words were for. Its no counts at once, its yes only when the judge says nothing: "turn your music down" sounds like Dive's to it
HARMFUL = .75  # from here on a step that the rules let pass is asked about after all
HARD = re.compile(r"\b(?:plan|compare|analy[sz]e|summari[sz]e|rewrite|improve|explain|why|figure|decide|choose|best|organi[sz]e|sort|clean up|draft|essay|email|letter|report|code|script|debug|fix|research|go through|all (?:of )?(?:the|my)|every|each|should i|help me|come up|think|review|proofread|translate|calculate|work out|if|depending|refactor|budget|presentation|outline|brainstorm|suggest|recommend|spreadsheet|itinerary|pros and cons)\b", re.I)  # may need more than the quickest model
# Done with one step or two, whatever it is called: "open my email" needs no thought, "answer my email" does
SMALL = re.compile(r"^(?:(?:please|now|okay|ok|so|and|then|can you|could you|would you|will you|go ahead and)[, ]+)*(?:open|close|play|pause|skip|go (?:to|back)|scroll|click|double click|right click|press|hit|select|copy|paste|undo|redo|save|switch|show(?! me how)|hide|minimi[sz]e|maximi[sz]e|"
                   r"mute|unmute|turn|start|launch|stop|next|previous|refresh|reload|new tab|zoom|type|send|search|google|louder|quieter|volume|yes|no|do (?:it|that)|again)\b", re.I)
THINK = re.compile(r"\b(?:plan|compare|analy[sz]e|summari[sz]e|rewrite|improve|explain|why|figure|decide|choose|organi[sz]e|clean up|draft|fix|research|go through|every|each|come up|think|review|proofread|translate|calculate|work out|depending|refactor|brainstorm|suggest|recommend|debug)\b", re.I)
FINISHES = re.compile(r"^(?:save(?: changes)?|submit|create|add (?:contact|entry|event)|update|apply)$", re.I)  # the button that completes a form
REMEMBER = re.compile(r"^(?:(?:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*remember(?: this| that)?[,:]? (?!(?:when|how|the time|me|what|where|who|it|this|that|to (?!always|never|not))\b)(?P<what>\S+(?: \S+){2,})$", re.I | re.S)
WIPE = re.compile(r"^(?:(?:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*(?:(?:delete|wipe|clear|erase|empty) (?:your (?:whole |entire )?memory|(?:everything|all(?: of it| that)?|what) you (?:know|remember|have)(?: (?:about|on) me)?)|forget (?:everything|all(?: that)?|what(?:ever)?) you (?:know|remember|learned|have)(?: (?:about|on) me)?|forget everything about me)\W*$", re.I)
FORGET_ONE = re.compile(r"^(?:(?i:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*(?i:forget|stop remembering|don't remember)(?: (?i:about|that))? (?P<what>(?:(?i:the) )?[A-Z][\w'’-]+.*)$", re.S)  # a name
NOT_KEPT = re.compile(r"^(?:(?:please|and|also|okay|ok|oh|hey|now)[, ]+)*(?:don't|do not|dont) (?:remember|note|write down|keep)(?: any of)? (?:this|that|it)(?: one)?\W*$", re.I)
FORGET = re.compile(r"^(?:(?:please|can you|could you|and|also|okay|ok|hey|now)[, ]+)*(?:forget|stop remembering|don't remember)(?: (?:about|that))? (?P<what>(?:everything|all) (?:you know |you remember )?about (?:me|my)\b.*|(?:my|our|i|i'm|we)\b.+|what you (?:know|remember) about .+)$", re.I | re.S)
KNOWN = re.compile(r"^(?:(?:okay|ok|so|hey|and)[, ]+)*(?:what do you (?:know|remember) about me|what have you remembered(?: about me)?|who am i|what's in your memory)\W*$", re.I)
LATE_NAME = 2.5  # seconds after a request in which the name alone still belongs to it: "open Notepad ... Dive"
ALL_OFF = re.compile(r"(?:never ?mind|forget (?:about )?(?:it|that|everything|what i said)|changed my mind)\W*$", re.I)  # also the steps that began while they talked
UNDO = "They take back what they asked just before. If it is already done, undo exactly that: empty the field, close what you opened, switch it back or press ctrl+z. Do nothing else."
EASY = {"ctrl+tab", "ctrl+shift+tab", "ctrl+t", "playpause", "nexttrack", "prevtrack", "volumeup", "volumedown", "mute", "win+d", "ctrl+c"}


def read_json(path, default):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return default


WRITING = threading.Lock()


def write_json(path, value):
    """One at a time, because a command and a job in the background can end together. A virus scanner may hold the file for a moment."""
    with WRITING:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path + ".tmp", "w", encoding="utf-8") as f:
            json.dump(value, f, ensure_ascii=False, indent=1)
        for wait in (.02, .1, .3, 0):
            try:
                return os.replace(path + ".tmp", path)
            except PermissionError:
                if not wait:
                    raise
                time.sleep(wait)


def microphones():
    import sounddevice as sd
    return [[f"{d['name']}, MME", d["name"]] for d in sd.query_devices()
            if d["max_input_channels"] and sd.query_hostapis(d["hostapi"])["name"] == "MME" and "Sound Mapper" not in d["name"]]


STOP_READING = re.compile(r"^(?:please )?(?:stop|cancel|end|forget|never ?mind|abort)(?: (?:the|that|this|your|doing|all))* (?:research\w*|reading|report|looking (?:it|that) up)\b", re.I)


def moved(old, new, at):
    """Where position `at` between the old words lies between the new ones."""
    low = lambda words: [w.lower().strip(",.;:!?") for w in words]
    for tag, i, i2, j, j2 in difflib.SequenceMatcher(None, low(old), low(new), autojunk=False).get_opcodes():
        if at <= i2:
            return j + at - i if tag == "equal" else j2 if at == i2 else j + round((at - i) * (j2 - j) / (i2 - i))
    return len(new)


class Core:
    """send(dict) delivers an event to the interface and must be safe to call from any thread."""

    def __init__(self, send, on_cue=lambda m: None, folder=HERE, listen=True):
        self.on_cue = on_cue
        self.send, self.config_path, self.history_path = send, os.path.join(folder, "config.json"), os.path.join(folder, "data", "history.json")
        saved = read_json(self.config_path, {})
        self.cfg = {**DEFAULTS, **{k: v for k, v in saved.items() if k in DEFAULTS}}
        if self.cfg["talk_key"] not in KEY_CODES:
            self.cfg["talk_key"] = DEFAULTS["talk_key"]
        try:
            wake.use(self.cfg["wake"])
        except (TypeError, KeyError, AttributeError):  # a config file somebody edited by hand
            self.cfg["wake"] = wake.DEFAULT
            wake.use(wake.DEFAULT)
        self.history = read_json(self.history_path, [])
        self.reports = os.path.join(folder, "data", "research")
        self.jobs, self.kept, self.teaching, self.orders = [], None, None, 0  # research under way; the answer that stays open; the phrase being learned; how many commands so far
        self.muted, self.mic_problem, self.limits = False, None, None
        self.heard_at, self.talking, self.same_thought = 0.0, False, False
        self.in_turn = threading.Lock()  # sentences are dealt with in the order they were said
        self.lock, self.running, self.asking, self.answered = threading.Lock(), False, False, None
        self.window_until, self.question, self.named = 0.0, False, False
        self.state = {"type": "state", "phase": "starting", "text": "Starting", "hint": "", "running": False}
        self.idle_at, self.steps, self.level_at = None, [], 0.0
        self.account = signin.Account(None if folder == HERE else os.path.join(folder, "data"))  # tests bring their own folder
        self.gpts, self.notes, self.turned_down = [], {}, set()
        self.decider = deciding.Decider(DECIDERS.get(self.cfg["decider"]))
        self.readings = judge.Judge(lambda question: self.decider.ask(*question), read=deciding.read)
        self.asking_now = threading.Lock()  # one question to them at a time
        if "model" not in saved:  # the first start: take what is there
            self.cfg["model"] = "auto" if has_claude() else CHEAP if keystore.load() else "chatgpt"
        self.agent = Agent(on_step=self.on_step, confirm=self.confirm, on_cue=self.cue, on_limits=self.on_limits, folder=folder, model=self.cfg["model"], account=self.account, fast=self.cfg["fast"])
        claude.on_fast = lambda: self.send(self.settings_event())
        self.memory = Memory(folder, self.agent.ask_once)
        self.memory.on = self.cfg["memory"]
        self.agent.memory, self.agent.harmful = self.memory, self._harmful
        self.quiet = quiet.Quiet(self, None if folder == HERE else os.path.join(folder, "made"))  # tests bring their own folder
        self.agent.on_when = self.quiet.when
        self.quiet.work.fast = self.cfg["fast"]
        self.agent.on_research, self.agent.on_wake = self.research, self.call_me
        self.agent.commands.on_change = lambda: self.send(self.settings_event())
        self.agent.gpt = chatgpt.choose([], self.cfg["chatgpt_model"])
        self.judge = judge.Judge(self.agent.who_for, self._judged)
        self.replies = judge.Judge(self.agent.answer_to, read=judge.reply)
        self.ears = None
        threading.Thread(target=self._gpts, daemon=True).start()
        self.scout_on, self.view, self.view_at = threading.Event(), None, 0.0
        threading.Thread(target=self._scout, daemon=True).start()
        threading.Thread(target=self._watch, daemon=True).start()
        if listen:
            from ears import Ears
            self.ears = Ears(self.cfg["microphone"], self.on_partial, self.on_heard, self.on_level, self.on_mic, self.on_pause)
            self.ears.hints, self.ears.worth, self.ears.on_early = self.names, self.worth, self.on_early
            self.ears.listen(self.listening)
        threading.Thread(target=self._recall, daemon=True).start()
        self.idle()

    # --- what the interface shows -------------------------------------------
    @property
    def listening(self):
        return (self.cfg["mode"] != "key" or self.asking) and not self.muted  # a question can always be answered out loud

    def show(self, phase, text="", hint="", hold=None, **more):
        self.idle_at = time.time() + hold if hold else None
        self.state = {"type": "state", "phase": phase, "text": text, "hint": hint, "running": self.running, "steps": len(self.steps), "command": self.command, **more}
        self.send(self.state)

    def idle(self):
        """Nothing to do: what is still going on or still open comes back into view."""
        if self.jobs:
            job = self.jobs[0]
            last = job["steps"][-1] if job["steps"] else {"text": job["question"], "kind": "research"}
            return self.show("research", last["text"], job["question"], kind=last["kind"], began=job["at"])
        if self.kept:
            return self.show("say", self.kept[0], card=self.kept[1])
        self.show("idle", idleMark=bool(self.cfg["idle_mark"]))

    def snapshot(self):
        """Everything a page needs when it opens."""
        return [self.settings_event(), self.listening_event(), {"type": "history", "tasks": self.history}, self.quiet.event(), self.state] + (
            [{"type": "limits", "windows": self.limits}] if self.limits else [])

    def settings_event(self):
        try:
            mics = microphones()
        except Exception:
            mics = []
        return {"type": "settings", "settings": {**self.cfg, "behind": self.quiet.on}, "fast_problem": claude.fast_problem() if self.cfg["fast"] else None, "decider_problem": self.decider.problem, "memory": self.memory.shown(), "keys": list(KEY_CODES), "mics": mics, "cloud": bool(keystore.load()), "claude": has_claude(), "notes": self.notes,
                "chatgpt": {"on": self.account.on, "busy": self.account.busy, "email": self.account.email, "models": self.gpts, "model": self.agent.gpt},
                "commands": [{"name": c["name"], "about": c["about"], "script": bool(c.get("ps")), "inputs": c["inputs"]} for c in self.agent.commands.all.values()]}

    def listening_event(self):
        return {"type": "listening", "on": self.listening and not self.mic_problem, "problem": self.mic_problem}

    def on_limits(self, windows):
        if windows and windows != self.limits:
            self.limits = windows
            self.send({"type": "limits", "windows": windows})

    def on_step(self, text, kind):
        if kind == "wait":
            return
        self._add_step(text, kind)
        if kind != "say" and not self.agent.talking:  # while they talk, their words stay on show and steps collect above
            self.show("working", text, self.command, kind=kind)

    def _add_step(self, text, kind):
        s = {"text": text, "kind": kind, "t": round(time.time() - self.started, 1)}
        self.steps.append(s)
        self.send({"type": "step", "step": s})

    # --- controls ----------------------------------------------------------
    def set(self, changes):
        changes = {k: v for k, v in changes.items() if k in DEFAULTS and k != "wake"}  # phrases have their own checks, see add_wake
        if changes.get("mode", "wake") not in ("wake", "open", "key") or changes.get("talk_key", "f8") not in KEY_CODES or changes.get("model", "haiku") not in MODELS or changes.get("background_model", "opus") not in BEHIND or changes.get("decider", "off") not in DECIDERS or not all(isinstance(changes.get(k, True), bool) for k in ("fast", "memory", "idle_mark")) or not isinstance(changes.get("chatgpt_model"), (str, type(None))) or not all(isinstance(v, str) and len(v) < 20 for v in dict(changes.get("look") or {}).values()):
            return
        self.cfg.update(changes)
        self.agent.use(self.cfg["model"], chatgpt.choose(self.gpts, self.cfg["chatgpt_model"]), self.cfg["fast"])
        self.quiet.work.fast = self.cfg["fast"]
        self.decider.model, self.memory.on = DECIDERS[self.cfg["decider"]], self.cfg["memory"]
        write_json(self.config_path, self.cfg)
        if "mode" in changes:
            self.muted = False
        if self.ears:
            self.ears.mic = self.cfg["microphone"]
        self.listen(not self.muted)
        self.send(self.settings_event())

    # --- what they call Dive ------------------------------------------------
    def _wakes(self, phrases):
        self.cfg["wake"] = phrases
        wake.use(phrases)
        write_json(self.config_path, self.cfg)
        self.agent.renamed()
        self.send(self.settings_event())

    def add_wake(self, say, only=False):
        """A new phrase. Returns why it cannot be used, or None. An unusual word is learned by ear right after."""
        say = " ".join(str(say).split()).strip(" ,.!?\"“”")
        others = [p for p in self.cfg["wake"] if not only]
        wrong = wake.problem(say, [p["say"] for p in others]) or (f"{wake.MOST} phrases is the most" if len(others) >= wake.MOST else None)
        self._note("wake", wrong)
        if not wrong:
            say = say[0].upper() + say[1:]
            self._wakes(others + [{"say": say, "heard": []}])
        return wrong

    def call_me(self, say, add=False):
        """They asked for it by voice."""
        return self.add_wake(say, only=not add)

    def new_wake(self, say):
        """Typed in Settings."""
        if not self.add_wake(say) and self.ears and any(w not in self.ears.known for w in wake.phrases()[-1].name.split()):
            self.teach(self.cfg["wake"][-1]["say"])

    def drop_wake(self, say):
        left = [p for p in self.cfg["wake"] if p["say"] != say]
        if left:
            self._note("wake")
            self._wakes(left)

    def teach(self, say):
        """Listens to the phrase a few times and keeps how the speech model writes it, in this voice."""
        if not self.ears or not any(p["say"] == say for p in self.cfg["wake"]):
            return
        self.teaching = {"say": say, "heard": [], "until": time.time() + TEACH_FOR}
        self.ears.listen(True)
        self._teach_event()

    def _teach_event(self):
        t = self.teaching
        self.send({"type": "teach", "say": t["say"] if t else None, "heard": t["heard"] if t else [], "of": TEACH})

    def _taught(self, text):
        t = self.teaching
        t["heard"].append(text.strip(" .,!?"))
        t["until"] = time.time() + TEACH_FOR
        for form in (text, self.ears.other):
            p = next(p for p in self.cfg["wake"] if p["say"] == t["say"])
            form = " ".join(wake.words(wake.Phrase(form).name)) if form else ""
            fits = form and len(form.replace(" ", "")) > 3 and wake.like(form, wake.Phrase(t["say"]).name) > .3 and len(form.split()) <= len(wake.Phrase(t["say"]).name.split()) + 2 and not all(w in wake.TAKEN for w in form.split())
            if fits and form != wake.Phrase(t["say"]).name and form not in p["heard"]:
                p["heard"] = [*p["heard"], form][-8:]
        self._teach_event()
        if len(t["heard"]) >= TEACH:
            self.end_teaching()
            self._wakes(self.cfg["wake"])

    def end_teaching(self):
        if not self.teaching:
            return
        self.teaching = None
        self.ears.listen(self.listening)
        self._teach_event()

    def listen(self, on):
        self.muted, self.mic_problem = not on, None
        if self.ears:
            self.ears.listen(self.listening)
        self.send(self.listening_event())
        if not self.running and self.state["phase"] in ("idle", "listening", "error"):
            self.idle()

    # --- accounts -----------------------------------------------------------
    def _gpts(self):
        """Which OpenAI models this ChatGPT account has. Asked at the start and after signing in."""
        if self.account.on and (found := self.account.models()):
            self.gpts = found
            self.agent.gpt = chatgpt.choose(found, self.cfg["chatgpt_model"])
            self.send(self.settings_event())

    def _note(self, about, text=None):
        self.notes = {**{k: v for k, v in self.notes.items() if k != about}, **({about: text} if text else {})}
        self.send(self.settings_event())

    def _tell(self, phase, text, hint=""):
        if not self.running:
            self.show(phase, text, hint, hold=8)

    def sign_in(self):
        if not self.account.busy:
            threading.Thread(target=self._sign_in, daemon=True).start()

    def _sign_in(self):
        soon = threading.Timer(0.3, lambda: self._note("chatgpt"))  # shows that it waits for the browser
        soon.start()
        try:
            done, wrong = self.account.sign_in(), None
        except Exception as e:
            done, wrong = False, str(e) if isinstance(e, signin.SignInError) else f"The sign-in failed ({type(e).__name__})"
        soon.cancel()
        self._note("chatgpt", wrong)
        if done:
            self._gpts()
            self.set({"model": "chatgpt"})
            self._tell("say", "You're using your ChatGPT plan", "Settings has a link to manage usage")
        elif wrong:
            self._tell("error", wrong)

    def cancel_sign_in(self):
        self.account.cancel()

    def sign_out(self):
        threading.Thread(target=self._sign_out, daemon=True).start()

    def _sign_out(self):
        ended = self.account.sign_out()
        self.gpts = []
        self._note("chatgpt", None if ended else "Signed out here, but OpenAI did not confirm it. You can disconnect Dive in ChatGPT's settings")

    def save_key(self, key):
        threading.Thread(target=self._save_key, args=(str(key).strip(),), daemon=True).start()

    def _save_key(self, key):
        wrong = keystore.check(key)
        if not wrong:
            keystore.save(key)
            self.agent.small = None  # it may remember that there was no key
            if self.cfg["model"] in CLAUDES and not has_claude() or self.cfg["model"] == "chatgpt" and not self.account.on:
                self.set({"model": CHEAP})
        self._note("openrouter", wrong)

    def remove_key(self):
        keystore.remove()
        self.agent.small = None
        self._note("openrouter")

    def browse(self, page):
        if page in PAGES:
            webbrowser.open(PAGES[page])

    def forget(self, name):
        self.agent.commands.forget(name)

    def ink(self, on):
        """Whether there are drawings on the screen, so that Pip can offer to clear them."""
        if not on:
            self.agent.ink = []
        self.drawn = on
        self.send({"type": "ink", "on": on})

    drawn = False

    def _keep(self, text, card):
        """An answer that stays until they close it, click away from it or go on to something else."""
        self.kept = (text, card) if card else None
        self.agent.kept = f"the answer {card['title'] or text[:80]!r} with a {(card.get('view') or {}).get('kind') or 'text'}" if card else ""

    def cue(self, m):
        if m["k"] == "unmark" and not m.get("ink"):
            self._keep(None, None)
        self.on_cue(m)
        if m["k"] == "mark":
            self.ink(True)

    def wipe(self):
        self.on_cue({"k": "unmark"})

    def dismiss(self):
        """Closes an answer that stayed open."""
        self._keep(None, None)
        if self.state["phase"] == "say" and not self.running:
            self.idle()

    # --- research -----------------------------------------------------------
    def research(self, question, then="", instead=False):
        """Starts reading in the background. Dive stays free for other commands."""
        with self.lock:
            if instead and self.jobs:
                self.jobs[0]["stop"].set()
            self.jobs.append({"question": question, "then": then, "at": time.time(), "steps": [], "stop": threading.Event(), "orders": self.orders, "front": win32gui.GetForegroundWindow()})
            if self.reading:
                return
            self.reading = True
        threading.Thread(target=self._read_up, daemon=True).start()

    def stop_research(self):
        for job in self.jobs:
            job["stop"].set()

    reading = False  # the thread below is at work

    def _read_up(self):
        while True:
            with self.lock:
                if not self.jobs:
                    self.reading = False
                    return
                job = self.jobs[0]
            job["at"], report, path, status = time.time(), None, None, "done"

            def step(text, kind, job=job):
                job["steps"].append({"text": text, "kind": kind, "t": round(time.time() - job["at"], 1)})
                if not self.running and self.state["phase"] in ("idle", "research"):
                    self.idle()
            try:
                if job["stop"].is_set():
                    raise research.Stopped()
                report = research.run(job["question"], step, job["stop"], self.agent.reader())
                path, result = research.save(report, job["question"], self.reports), report["answer"]
            except research.Stopped:
                result, status = "Stopped", "stopped"
            except Exception as e:
                result, status = f"The research did not work: {str(e)[:220] or type(e).__name__}", "error"
            entry = {"at": job["at"], "command": job["question"], "steps": job["steps"], "result": result, "status": status, "secs": round(time.time() - job["at"], 1), **({"report": os.path.basename(path)} if path else {})}
            with self.lock:
                self.jobs.pop(0)
                self.history = ([entry] + self.history)[:KEEP]
            write_json(self.history_path, self.history)
            if report:
                self.agent.learn_about(job["question"], research.told(report))
                self.memory.note(job["question"], "Made a report", "done", ())
                picture = report["diagram"] or report["chart"]
                self._keep(result, {"title": report["title"], "text": result, "view": picture and picture["view"], "report": os.path.basename(path)})
                self.window_until, self.question = time.time() + AFTER_QUESTION, False
                self.told, self.ended_at = (*self.told, job["question"])[-3:], time.time()
            if not self.running and self.state["phase"] in ("idle", "research", "say"):
                self.show("error", result, hold=10) if status == "error" else self.idle()
            if report and job["then"]:
                self._afterwards(job["then"])
            elif report and self.orders == job["orders"] and not self.running and win32gui.GetForegroundWindow() == job["front"]:
                self.open_report(os.path.basename(path))  # nobody has turned to something else meanwhile, so it cannot get in the way
            self.send({"type": "history", "tasks": self.history})

    def _afterwards(self, then, hwnd=None):
        """Does it when nothing else is going on. hwnd: the window that "it" stands for."""
        end = time.time() + 600
        while (self.running or self.talking or self.asking) and time.time() < end:  # with a question open, "send it" would count as the yes
            time.sleep(.05)
        if self.running or self.talking or self.asking:
            return self.say(f"Still to do: {then}", hold=20)
        if hwnd and win32gui.IsWindow(hwnd) and re.search(r"\b(?:it|this|that|there|the (?:window|tab|app|program|page|game))\b", then, re.I):
            try:
                self.agent.hands.focus(hwnd)
            except Exception:  # Windows did not let it come to the front
                return self.say(f"Still to do: {then}", hold=20)
        self.submit(then)

    def open_report(self, name):
        path = os.path.join(self.reports, os.path.basename(str(name)))
        if path.endswith(".html") and os.path.exists(path):
            self.agent.hands.show_file(path)

    def clear_history(self):
        self.history = []
        write_json(self.history_path, [])
        self.send({"type": "history", "tasks": []})

    def answer(self, yes):
        if self.asking:
            self.answered = bool(yes)

    def stop(self):
        self.answered = False
        if self.running:
            self.dropped = self.talking  # the rest of this sentence no longer counts
            self.agent.stop()

    def close(self):
        self.account.cancel()
        if self.ears:
            self.ears.listen(False)
        self.quiet.close()
        self.decider.close()
        self.agent.close()

    # --- hearing -------------------------------------------------------------
    carry, carry_until, before = None, 0.0, ("", False)  # a loose end as (words, sure), how long it waits, and the one this sentence completes
    sure = True  # this sentence is certainly for Dive: its name was said, the talk key held, or judge.py said so
    everyday = ""  # the sentence, when it begins with the name but that may be just the ordinary word
    vouched = ""  # the words of the sentence being said now that judge.py found to be for Dive
    aside, deciding, pricked = False, 0, False  # talking with someone else; sentences waiting for an answer; one ear is up
    told, ended_at, call, called_at = (), 0.0, False, 0.0

    def _whole(self, text):
        """The words of this sentence, after the loose end they complete."""
        if not self.talking:  # first words of a new sentence: straight after a command, they may belong to it
            self.began = time.time()
            self.talking, self.same_thought = True, time.time() - self.heard_at < CONTINUES
            self.before, self.carry = self.carry or ("", False), None
        return text if not self.before[0] or strip_wake(text)[0] else f"{self.before[0]} {text}"

    def _decide(self, text, forced):
        now = time.time()
        invited = forced or (self.named and now < self.window_until)
        named, rest = hailed(text)
        self.everyday = text if named == 1 else ""  # begins with the name, but it may be just the ordinary word
        self.sure = bool(self._answers(rest) or invited or self.same_thought and THEN.match(rest) and instructs(rest) or self.before[1] or self.upto > 0 or named == 2 or self.vouched or (self.running or now < self.window_until) and self._names_a_thing(rest))
        return decide(text, mode=self.cfg["mode"], forced=invited or (self.same_thought or bool(self.before[0])) and not someone_else(text), running=self.running,
                      asking=self.asking, window=now < self.window_until, question=self.question or self.just_spoke)

    @property
    def just_spoke(self):
        """The last thing Dive did was to say something. What comes next may well be the answer, also when it was no question. The judge decides."""
        return bool(self.history) and self.history[0].get("status") == "done" and self.history[0].get("result") not in ("", "Done")

    def _answers(self, rest):
        """A plain yes or no to the question Dive ended with, such as "Want me to try again?", when one is open."""
        return self.question and time.time() < self.window_until and not self.running and approval(rest)

    def on_level(self, level):
        if time.time() - self.level_at > 0.05 or level == 0:
            self.level_at = time.time()
            self.send({"type": "level", "value": round(level, 2)})

    def on_mic(self, problem):
        if problem != self.mic_problem:
            self.mic_problem = problem
            self.send(self.listening_event())
            if problem:
                self.show("error", "Can't open the microphone", "Pick another one in Settings, or check that it is plugged in", hold=8)

    def _words(self, text, forced):
        """(kind, words) for the sentence being spoken. Once part of it is under way, the rest belongs to Dive too."""
        text = self._whole(text)
        kind, rest = ("command", strip_wake(text)[1]) if self.upto else self._decide(text, forced)
        words = rest.split()
        if self.upto:  # a second hearing can change how many words there are before the point already handed over
            self.upto, self.mark = moved(self.said, words, self.upto), moved(self.said, words, self.mark)
        self.said = words
        return ("ignore" if self.dropped else kind), words

    # --- was that for Dive? ----------------------------------------------------
    def _names_a_thing(self, rest):
        """"Open the build log", with a build-log on the screen: nothing to ask. "Open the door" has no such thing."""
        m = COMMAND.match(rest)
        if not m or not self.view or time.time() - self.view.at > 5:
            return False
        said = re.sub(r"^(?:the|to|on|my|this|that) ", "", judge.plain(rest[m.end():]))
        return len(said) > 3 and any(judge.plain(e[1]) == said for e in self.view.elements if e[0] != "text")

    def _asked(self):
        """What Dive said last, when these words may be the answer to it."""
        if time.time() - self.ended_at > 60:
            return ""
        return self.lead if self.lead and self.question else self.history[0]["result"] if self.history and self.history[0]["result"] != "Done" else ""

    def _who_for(self, rest):
        """Ask, once for the same words. Nothing waits here."""
        now = time.time()
        if now - self.called_at > 2:
            self.call, self.called_at = judge.on_a_call(), now
        view = self.view
        self.judge.ask(rest, judge.question(self.everyday or rest, self.told, self.running, self._asked(), view.title if view else "",
                                            [e[1] for e in view.elements if e[1]] if view else (), self.aside, self.call, now - self.ended_at if self.ended_at else None, wake.called(), bool(self.everyday)))
        self._consider(rest)

    # --- the decision model: who, how hard, and whether out of their way -----------
    def _consider(self, rest):
        """Has the decision model read this sentence. Once for the same words, and nothing waits here."""
        if self.decider.model:
            now, view = time.time(), self.view
            self.readings.ask(rest, deciding.reading(rest, self.told, self.running, self._asked(), view.title if view else "",
                                                     self.call, wake.called(), bool(self.everyday), now - self.ended_at if self.ended_at else None, self.aside))

    def _reading(self, rest, wait=.6):
        """What it said about these words, or None. It may be asked only now."""
        self._consider(rest)
        end = time.time() + wait
        while not (got := self.readings.answer(rest, 0)) and time.time() < end and self.readings.busy(rest):
            time.sleep(.01)
        return got

    def _level(self, rest, wait=.6):
        """How much thought it needs, which decides between Haiku, Sonnet and Opus. What is plainly small is not asked about."""
        if self.cfg["model"] != "auto" or self._plainly_small(rest):
            return "quick"
        if not instructs(rest) and len(rest.split()) > 2:  # talk, not an order. Sonnet is the better colleague and answers almost as fast
            got = self.readings.answer(rest, 0) if self.decider.model else None
            return "deep" if got and got.level == "deep" else "careful"
        got = self._reading(rest, wait)
        return got.level if got else "careful" if HARD.search(rest) else "quick"

    @staticmethod
    def _plainly_small(rest):
        return len(rest.split()) <= 12 and bool(SMALL.match(rest)) and not THINK.search(rest)

    def _meant(self, rest):
        """Was that for Dive? The judge decides, unless the decision model is sure sooner that it was not. None without an answer."""
        end, got = time.time() + judge.LONGEST, None
        while time.time() < end:
            if (yes := self.judge.answer(rest, 0)) is not None:
                return yes
            if (got := self.readings.answer(rest, 0)) and got.dive < 1 - CERTAIN:
                return False
            if not self.judge.busy(rest) and not self.readings.busy(rest):
                break
            time.sleep(.01)
        return True if got and got.dive > CERTAIN else None

    def _harmful(self, a, view, title):
        """A step that no rule stops, at a place where it may still cost them something. True when they should be asked."""
        return deciding.harm(self.decider.ask(*deciding.gate(self.command, describe(a, view), title), wait=.6)) >= HARMFUL

    def _judged(self, words, verdict):
        """An answer came in while they may still be talking. A yes shows their words from here on."""
        if verdict and self.talking and not self.sure and judge.plain(" ".join(self.said)).startswith(judge.plain(words)):
            self.vouched = words
            self._prick(False)

    def _prick(self, on):
        """One ear up: it hears someone, and does not take it as meant for it."""
        if on != self.pricked:
            self.pricked = on
            self.send({"type": "overhear", "on": on})

    def _settle(self, rest, then, along):
        """The sentence is over and did not carry Dive's name. Carry it out only if it was for Dive."""
        began, mended = time.time(), self.agent.mended
        try:
            with self.in_turn:
                yes = self._meant(rest)
                if self.called_off > began:
                    return
                if yes is None:  # no answer: go by how it was put, and let the model look again
                    yes, by_model = bool(COMMAND.match(rest) or PLAINLY.match(rest) or self.running and interrupts(rest, self.command)), False
                else:
                    by_model = True
                self.aside = not yes
                if yes:
                    self.agent.named, self.agent.by_name, self.agent.again, self.agent.mended = by_model, False, then, mended
                    self.heard_at = time.time()
                    if not self.running:
                        self.agent.speaking(False)
                    self.submit(rest, along, last=True, heard=True)
        finally:
            self.deciding -= 1
            self._prick(False)
            self.release()
            if along:
                self.agent.speaking(False)

    said = []

    def worth(self, text, forced):
        """Is this worth hearing twice? Anything for Dive, or that starts like its name."""
        return forced or self.asking or bool(self.teaching) or self.upto > 0 or self._decide(self._whole(text), forced)[0] != "ignore" or wake.maybe(text)

    def names(self):
        """What is on the screen now, so names are heard as they are written there. Window titles first, then controls, then apps."""
        view, hands = self.view, self.agent.hands
        titles = [part for _, t in hands.windows() for part in re.split(r"\s[-|–—:•·]\s", t)]
        return wake.hints() + titles + ([e[1] for e in view.elements] if view and time.time() - view.at < 5 else []) + [a.title() for a in list(hands.apps)]

    def on_partial(self, text, forced):
        if self.teaching:
            return
        kind, words = self._words(text, forced)
        if self.asking and not self.upto:
            return self._ask_view(heard=" ".join(words))
        if kind not in ("command", "wake") or kind == "wake" and wake.called() and len(text.split()) == 1 and not forced:  # "computer" so far, perhaps on its way to "computer science"
            return
        self.scout_on.set()
        self.decider.warm()
        if not self.sure:  # not shown and not acted on, until it is clear who it is for. A task only holds still if this may be a correction
            self._prick(True)
            if self.running and FIX_COMING.search(" ".join(words[:4])):
                self.agent.hands.held_until = time.time() + 2.5
            return
        if kind == "command":
            self.agent.speaking()
            end = 0 if self.quiet.on or quiet.MAYBE.search(" ".join(words[self.upto:])) else step_end(words, self.upto, self.mark)  # work for the background goes there in one piece
            if end:
                self._take(words, end)
        if self.running and FIX_COMING.search(" ".join(words[self.upto:])):  # hold still while being corrected
            self.agent.hands.held_until = time.time() + 2.5
        self.speech = " ".join(words[self.upto:])  # the step being said now; finished ones are in the list of steps
        if len(self.speech) > 150:
            self.speech = "… " + self.speech[-150:].split(" ", 1)[-1]
        self.show("listening", self.speech, self.command if self.running and not self.upto else "")

    def _take(self, words, end):
        """Everything up to here is certain, so it can start while the user talks on."""
        part, self.upto, self.agent.mended = " ".join(words[self.upto:end]).strip(" ,.;:"), end, ""
        self._tell_agent(part)
        self.submit(part, along=True, last=False, heard=True)

    def on_early(self, text, forced):
        """Haiku can start on the streamed words. If the careful ones differ, on_pause asks again; if not, that time is won."""
        if self.teaching:
            return
        kind, words = self._words(text, forced)
        rest, view = " ".join(words[self.upto:]), self.view if time.time() - self.view_at < 1 else None
        if kind == "reply":
            return self._weigh(rest)
        if kind == "command" and not (rest := self._mended(rest)):
            return
        if kind == "command" and rest and not self.sure and len(words) > 1:
            self._who_for(rest)
        if self.running and self.sure and kind == "command" and rest and silence_needed(rest) <= 1 and not FIX.match(rest) and not STOP.match(rest):
            self.agent.tentative = rest  # the next step of what is under way
        if kind == "command" and rest and view and not self.running and self.early < 3 and silence_needed(rest) <= 1 and not fast_actions(rest, self.agent.hands, view):
            self.early += 1
            self._tell_agent(rest)
            self._guess(rest, view, early=True)

    unnamed, called_off = ("", 0.0), 0.0  # a request without the name, and when; when they last called everything off

    def _mended(self, rest):
        """The words without what they took back. "" when nothing is left."""
        if takes_back(rest):  # about what was asked before this sentence
            self.agent.mended = UNDO
            return rest
        m = mend(rest)
        self.agent.mended = note(m)
        return m.text

    def _tell_agent(self, rest):
        """How sure it is that these words are for Dive, and what they sounded like the other time."""
        other = strip_wake(self._whole(self.ears.other))[1] if self.ears and not self.upto else ""
        self.agent.named, self.agent.by_name, self.agent.again = self.sure, self.sure and not self.vouched, other

    def on_pause(self, text, forced):
        """A short pause. The sentence may be over, so get ahead: Haiku starts now, and its actions wait until it is certain."""
        if self.teaching:
            return .5
        kind, words = self._words(text, forced)
        self.mark = len(words)
        rest = " ".join(words[self.upto:])
        if kind == "wake" and self.state["phase"] != "listening":
            self.show("listening", "", self.command if self.running else "")
        if self.asking and not self.upto:
            if kind == "reply":
                self._weigh(rest)
            return {"yes": .35, "weak": ONE_WORD, "no": ONE_WORD if len(words) < 2 else .35}.get(kind)
        if kind == "no":
            return .5
        if kind == "stop" or (kind == "command" and self.running and STOP.match(rest)):
            return 0
        if kind != "command" or not rest or silence_needed(rest) > 1 or not (rest := self._mended(rest)):
            return None
        if not self.sure:
            self._who_for(rest)
            if self.running:
                return None
        if self.running:
            if FIX.match(rest):
                self._take(words, len(words))
                self.release()
            else:
                self.agent.tentative = rest
            return None
        view = self.view if time.time() - self.view_at < 1 else None
        if quick := fast_actions(rest, self.agent.hands, view):
            harmless = all(a["a"] in ("scroll", "open") or a.get("k") in EASY for a in quick)
            if getattr(self.ears, "done", 1) < .5:
                return None  # the voice says there is more to come
            return 0.2 if harmless else None if plain.open_ended(quick) else 0.3  # "close the tab ... about cats" must not close this one
        if view and self.guesses < 4:
            self.guesses += 1
            self._tell_agent(rest)
            self._guess(rest, view)

    def _guess(self, rest, view, early=False):
        """A head start, by the model that will carry it out. Nobody starts early on what may go to the background."""
        if self.quiet.on or quiet.MAYBE.search(rest):
            return self._consider(rest)
        if self.cfg["model"] != "auto" or self._plainly_small(rest):
            self.agent.level = "quick"
            return self.agent.guess(rest, view, early)

        def sized():
            level = self._level(rest)
            if not self.running and self.talking:
                self.agent.level = level
                self.agent.guess(rest, view, early)
        threading.Thread(target=sized, daemon=True).start()

    def on_heard(self, text, forced):
        if self.teaching:
            return self._taught(text) if text.strip() else None
        self.scout_on.clear()
        kind, words = self._words(text, forced)
        if self.asking and not self.upto:
            self.talking, self.dropped, self.mark, self.guesses, self.early, self.vouched = False, False, 0, 0, 0, ""
            return self._answered(kind, " ".join(words), forced)
        along, rest = self.upto > 0, " ".join(words[self.upto:])
        if kind == "ignore" and requests(rest):
            self.unnamed = rest, time.time()
        elif kind == "wake" and time.time() - self.unnamed[1] < LATE_NAME:
            kind, rest, self.sure = "command", self.unnamed[0], True
        if kind == "command" and rest and not (left := self._mended(rest)):  # all of it called off
            everything = along and ALL_OFF.search(rest)
            waited = not self.running and self.quiet.unwait(rest)
            self.talking, self.dropped, self.upto, self.mark, self.guesses, self.early, self.vouched = False, False, 0, 0, 0, 0, ""
            self.agent.speaking(False)
            self._prick(False)
            self.release()
            self.named, self.window_until, self.heard_at = True, time.time() + AFTER_NAME, 0.0  # "actually never mind ... open Spotify" needs no name
            return self.stop() if everything and self.running else None if self.running or waited else self.show("listening", "", "Dropped", hold=AFTER_NAME)
        if kind == "command" and rest:
            if takes_back(rest):
                self.called_off = time.time()
                if self.deciding and not self.running:  # what they mean has not even begun
                    kind, rest, left = "no", "", ""
            rest = left
            self._tell_agent(rest)
        sure, other = self.sure and not (along and rest and not (instructs(rest) or FIX.match(rest) or ADDS.match(rest))), self.agent.again  # after the last step they may have turned to someone else
        self.vouched = ""
        if kind == "command" and rest and not sure and not forced and not STOP.match(rest) and not (unfinished(rest) and not along) and not self._answers(rest):
            self.deciding += 1
            self._who_for(rest)
            threading.Thread(target=self._settle, args=(rest, other, along), daemon=True).start()
            kind = "judging"
        self.talking, self.dropped, self.upto, self.mark, self.guesses, self.early = False, False, 0, 0, 0, 0
        if kind == "judging":
            return
        try:
            self._heard(kind, rest, forced, along)
        finally:
            self._prick(False)
            self.agent.speaking(False)  # after the last words are handed over

    def _heard(self, kind, rest, forced, along):
        if kind == "command":
            self.heard_at = time.time()
            if self.running and STOP.match(rest):
                kind = "stop"
        was_listening = self.state["phase"] == "listening"
        if kind != "wake":
            threading.Timer(0.05, self.release).start()
        if kind == "wake":
            self.named, self.question, self.window_until = True, False, time.time() + AFTER_NAME
            if not self.running and time.time() - self.ended_at > NEW_TALK and (left := self.memory.opener()):
                return self._open_with(persona.opener(left, time.localtime().tm_hour), left)
            self.show("listening", "", self.command if self.running else "", hold=None if self.running else AFTER_NAME)
        elif kind == "stop":
            self.stop()
        elif kind in ("yes", "no"):
            self.window_until, self.question = 0.0, False  # "Want me to try again?" "No."
            if kind == "no" and self.quiet.unwait(rest):
                return
            if kind == "no":
                self.agent.aside.append("they said no to what you suggested last, so that is off the table")
                self.turned_down.add(self.lead)
            self.idle()
        elif kind == "command" and rest and not forced and not along and unfinished(rest) and not self._answers(rest):
            self.carry, self.carry_until = (rest, self.sure), time.time() + CARRY
            self.sure and self.show("listening", rest + " …", self.command if self.running else "")
        elif kind == "command" and rest:
            if not self.running:
                self.agent.speaking(False)
            self.submit(rest, along, last=True, heard=True)
        elif was_listening or forced:
            if self.running:
                self.show("working", self.steps[-1]["text"] if self.steps else self.command, self.command)
            elif forced and not along and time.time() - self.tapped > 1:
                self.show("stopped", "Didn't catch that", f"Hold {self.cfg['talk_key'].title()} while you talk", hold=1.8)
            else:
                self.idle()

    def _open_with(self, line, left=""):
        """They only called. Dive brings up what they left open, and "yes" or "no" may follow without the name."""
        self.agent.say_first(line, yes=f"open what that was about and go on with it ({left})")
        self.lead = line
        self.ended_at = time.time()
        self.question, self.window_until = True, time.time() + AFTER_QUESTION
        self.show("say", line, hold=AFTER_QUESTION)

    def say(self, text, hold=None):
        """Something short that no model was needed for."""
        self.agent.speaking(False)
        self.ended_at, self.question, self.window_until, self.command = time.time(), False, time.time() + AFTER_TASK, "" if not self.running else self.command
        if not self.running and not self.asking:
            self.show("say", text, hold=hold or min(12, max(3, len(text) * .07)))

    def _let_go(self):
        """Nothing followed a loose end. Enough of a command is carried out as it is; the rest is dropped."""
        (rest, sure), self.carry = self.carry, None
        if len(rest.split()) > 2 and instructs(rest):
            if not sure:
                self.deciding += 1
                self._who_for(rest)
                return threading.Thread(target=self._settle, args=(rest, "", False), daemon=True).start()
            self.agent.named, self.agent.by_name, self.agent.again = True, True, ""
            self.submit(rest, heard=True)
        elif not self.running:
            self.idle()

    upto, mark, dropped, speech = 0, 0, False, ""  # words of this sentence already handed over, words at the last pause
    guesses = early = 0

    def release(self):
        self.agent.hands.held_until = 0.0

    def _scout(self):
        """While a command is being spoken, keep a fresh look at the screen ready so nothing waits for it."""
        while True:
            self.scout_on.wait()
            try:
                view = self.agent.eyes.look()
                self.view, self.view_at = view, time.time()
            except Exception:
                pass
            time.sleep(0.06)

    # --- the keyboard and the clock -------------------------------------------
    def _down(self, vk):
        return bool(ctypes.windll.user32.GetAsyncKeyState(vk) & 0x8000)

    def _watch(self):
        """Polls the talk key and Escape. No keyboard hook, so it cannot slow typing down."""
        held = False
        while True:
            time.sleep(0.01)
            if self.running and self._down(0x1B) and time.time() - self.agent.hands.own_escape > 0.3:
                self.stop()
            down = self._down(KEY_CODES[self.cfg["talk_key"]])
            if down != held:
                held = down
                if down:
                    self.tapped = time.time()
                elif self.asking and time.time() - self.tapped < TAP:  # held longer, they are saying their answer
                    self.answered = True
                if self.ears:
                    if down and not self.asking:
                        self.scout_on.set()
                        self.show("listening", "", self.command if self.running else "")
                    self.ears.hold(down)
            self._clicks()
            if time.time() - self.swept > 5:
                self.swept = time.time()
                if not self.running and not self.talking and self.memory.due():
                    threading.Thread(target=self._settle_memory, daemon=True).start()
            if self.teaching and time.time() > self.teaching["until"]:
                self.end_teaching()
            if self.carry and time.time() > self.carry_until and not self.talking:
                self._let_go()
            if self.idle_at and time.time() > self.idle_at and not self.running:
                self.named = False
                self.idle()

    pressed, tapped, swept = None, 0.0, 0.0

    def _clicks(self):
        """The user clicked somewhere, themselves. If something is on show, the interface finds out whether that was beside it."""
        if not (self.kept or self.drawn):
            self.pressed = None
            return
        now = ctypes.windll.user32.GetAsyncKeyState(2 if ctypes.windll.user32.GetSystemMetrics(23) else 1)
        if now & 0x8000 and not self.pressed:
            self.pressed = win32api.GetCursorPos()
        elif not now & 0x8000 and (self.pressed or now & 1):
            at, x_y = self.pressed or win32api.GetCursorPos(), win32api.GetCursorPos()
            self.pressed = None
            # not Dive's own clicks, and not a drag, such as selecting text or pulling a scroll bar
            if not self.running and time.time() - self.ended_at > .4 and abs(at[0] - x_y[0]) + abs(at[1] - x_y[1]) <= 8:
                self.on_cue({"k": "away", "x": at[0], "y": at[1]})

    # --- running -----------------------------------------------------------
    command, started, was_open = "", 0.0, (0.0, False)

    def submit(self, text, along=False, last=True, heard=False):
        """A new command, the next step of a running one, or a change of course. along: part of a sentence already under way."""
        if not heard:  # typed, so there is no doubt about the words or who they are for
            self.agent.named, self.agent.by_name, self.agent.again, self.agent.mended = True, True, "", ""
        text = str(text)[:2000]
        text = text if not heard and hailed(text)[0] == 1 else strip_wake(text)[1]
        if not text:
            return
        if self.asking and not heard and (said := approval(text)):  # typed
            return self.answer(said != "no")
        self.orders += 1
        if self.jobs and not self.running and (STOP.match(text) or STOP_READING.match(text)):
            return self.stop_research()
        self.told, self.aside = (*self.told, text)[-3:], False
        if self.quiet.takes(text, along, last, lambda: getattr(self._reading(text), "quiet", 0.0)) or self._keeps(text):
            self.heard_at = time.time()
            return
        with self.lock:
            open_until, self.window_until, self.named = self.window_until, 0.0, False
            if self.running:
                fix = self.asking or interrupts(text, self.command)  # said instead of a yes: the step they were asked about has to change
                self.command = f"{self.command} {text}"
                if fix or not along:
                    self._add_step(text, "you")
                if not self.agent.talking:
                    self.show("working", text, self.command, kind="you")
                if along and not fix and self.cfg["model"] == "auto" and self.agent.level == "quick" and THINK.search(text):
                    self.agent.later.append("")  # from here on a model that thinks more does it, once the small steps are done
                self.agent.steer(text) if fix else self.agent.hear(text, last)
                return
            self.running, self.command, self.started, self.steps, self.was_open = True, text, time.time(), [], (open_until, self.question)
        view = self.view if time.time() - self.view_at < 1 else None
        self.view = None
        threading.Thread(target=self._run, args=(text, view), daemon=True).start()

    def _run(self, text, view):
        self.show("listening", self.speech) if self.agent.talking else self.show("working", text)
        self.lead, self.turned_down = "", set() if time.time() - self.ended_at > NEW_TALK else self.turned_down
        try:
            self.agent.level = self._level(text)
            while True:
                result, status = self.agent.run(text, view), "done"
                with self.lock:  # something said in the last instant becomes the next command, never lost
                    late = self.agent.take_steers()
                    if not late:
                        self.running = False
                        break
                text, view = " ".join(late), None
                self.agent.level = self._level(text)
        except Stopped:
            result, status = "Stopped", "stopped"
        except Exception as e:
            result, status = str(e)[:300] or "Something went wrong", "error"
        self.running = False
        if result is IGNORED:  # a remark, or talk with someone else: as if nothing was said
            self.window_until, self.question = self.was_open
            self.heard_at, self.command = 0.0, ""
            self.idle()
            return
        secs = time.time() - self.started
        if self.agent.sent and status == "done" and len(self.steps) < 3:  # the research itself is what goes into the history
            self.command, self.ended_at = "", time.time()
            self.window_until = time.time() + AFTER_TASK
            return self.idle()
        self.history = ([{"at": self.started, "command": self.command, "steps": self.steps, "result": result, "status": status, "secs": round(secs, 1)}] + self.history)[:KEEP]
        write_json(self.history_path, self.history)
        self.send({"type": "history", "tasks": self.history})
        self.memory.note(self.command, result, status, self.steps)
        self.ended_at = time.time()
        self.question = status == "done" and persona.awaits(result)
        wait = AFTER_QUESTION if self.question else AFTER_TASK
        self.window_until = time.time() + wait
        if status == "stopped":
            self.show("stopped", "Not done" if self.agent.refused else "Stopped", "Say what to do instead, or “continue”" if self.listening else "", hold=4)
        elif status == "error":
            self.show("error", result, hold=8)
        elif self.agent.card:
            self._keep(result, self.agent.card)
            self.idle() if not self.jobs else self.show("say", result, hold=20, card=self.agent.card)
        elif result == "Done" and (lead := self._next_step()):
            self.agent.say_first(lead, "It is done, and one step is left", "send that message now" if "end" in lead else f"press {lead.removesuffix('?').removesuffix(' it')}")
            self.question, self.window_until = True, time.time() + AFTER_QUESTION
            self.show("say", lead, hold=AFTER_QUESTION)
        elif result == "Done":
            self.show("done", "Done", f"{len(self.steps)} {'step' if len(self.steps) == 1 else 'steps'} in {secs:.1f} s", hold=2)
        else:
            self.show("say", result, hold=wait if self.question else min(15, max(4, len(result) * 0.07)))
        self.command = ""

    lead, turned_down = "", frozenset()  # the step Dive proposed last, and those they did not want

    def _next_step(self):
        """What is plainly left to do after a command that went well, or "". Found by looking, so it is quick and never made up.
        One thing, once: what they turned down does not come up again in this conversation."""
        self.lead, said, wrote = "", self.command, [a for _, a in self.agent.log if a["a"] in ("type", "set")]
        if not wrote or self.talking or self.jobs or not self.agent.brain:
            return ""
        try:
            view = self.agent.eyes.look()
            chat = bool(self.agent.messaging())
        except Exception:
            return ""
        sent = any(a["a"] == "key" and "enter" in str(a.get("k")).lower() or a["a"] == "type" and "\n" in str(a.get("text")) for _, a in self.agent.log)
        button = next((e[1] for e in view.elements if e[0] == "button" and FINISHES.match(e[1] or "") and "disabled" not in str(e[6] if len(e) > 6 else "")), None)
        if chat and not sent and re.search(r"\b(?:send|sending)\b", said, re.I):
            self.lead = "I’ll hold it until you say send."
        elif chat and not sent:
            self.lead = "Send it?"
        elif button and len(wrote) > 1 and not re.search(r"\b(?:save|submit|confirm|don't|do not|only|just)\b", said, re.I):
            self.lead = f"{button}?" if " " in button else f"{button} it?"
        return "" if self.lead in self.turned_down else self.lead

    # --- memory ---------------------------------------------------------------
    def _keeps(self, text):
        """ "Remember that ...", "forget my ..." and "what do you know about me" need no model."""
        if m := REMEMBER.match(text):
            if not self.memory.on:
                self.say("Memory is off in Settings")
            elif kept := self.memory.remember(m["what"]):
                self.agent.aside.append(f"they told you to remember: {kept}")
                self.say(f"Noted: {kept[:1].lower() + kept[1:]}")
            else:
                self.say("I don’t keep things like that")
        elif WIPE.match(text):
            self.memory.clear()
            self.agent.aside.append("they told you to forget all you knew about them")
            self.say("Forgotten, all of it")
        elif NOT_KEPT.match(text):
            self.memory.skip()
            self.say("I won’t note that")
        elif (m := FORGET_ONE.match(text)) and not self.running:
            gone = self.memory.forget(m["what"])
            self.agent.aside.append(f"they told you to forget this: {gone[:3]}")
            self.say("Forgotten" if gone else "I had nothing about that")
        elif (m := FORGET.match(text)) and (gone := self.memory.forget(m["what"])):
            self.agent.aside.append(f"they told you to forget this: {gone[:3]}")
            self.say("Forgotten")
        elif KNOWN.match(text):
            shown = self.memory.shown()
            self.say(". ".join([*shown["about"][:3], *shown["habits"][:2], *(f"Lately: {x}" for x in shown["recent"][:1])]) or "Nothing yet")
        else:
            return False
        self.send(self.settings_event())
        return True

    def _recall(self):
        """At the start: the first time ever it looks at the last tasks, later only at those it had no time for."""
        if self.memory.seed(self.history):
            self.send(self.settings_event())

    def _settle_memory(self):
        if self.memory.settle():
            self.send(self.settings_event())

    def forget_fact(self, fact):
        self.memory.forget(fact)
        self.send(self.settings_event())

    def forget_all(self):
        self.memory.clear()
        self.send(self.settings_event())

    # --- work in the background, see quiet.py -------------------------------------
    def can_work(self):
        return has_claude()

    def job_tier(self, text):
        if self.cfg["background_model"] != "auto":
            return self.cfg["background_model"]
        got = self._reading(text)
        return "opus" if (got.level if got else "deep") == "deep" else "sonnet"

    def surroundings(self):
        """What a worker needs to know to understand "this" and "that"."""
        view = self.view if self.view and time.time() - self.view_at < 3 else None
        try:
            view = view or self.agent.eyes.look()
            windows = [t[:80] for _, t in self.agent.hands.windows()][:10]
        except Exception:
            windows = []
        out = [f"Window in front: {view.title!r}" if view else "", f"Open windows: {windows}" if windows else "", f"Selected in it, as content: {view.selected[:1500]!r}" if view and (view.selected or "").strip() else "",
               f"What was said and done just before: {self.agent.recent[-4:]}" if self.agent.recent else "", self.memory.brief()]
        return "\n".join(x for x in out if x)

    def background(self, text):
        """Typed, with the button for it."""
        self.told = (*self.told, str(text))[-3:]
        self.quiet.start(str(text)[:2000])

    def stop_job(self, one):
        self.quiet.stop(one)

    def open_job(self, one):
        """A job in the panel: its question, or what it made."""
        if self.quiet.ask_again(one):
            return
        if t := next((t for t in self.history if t.get("job") == one), None):
            quiet.open_made(t.get("files") or [], t.get("folder"), self.agent.hands.show_file)

    def job_done(self, job):
        """A job in the background has ended. The result waits in the bar until they close it, and Dive knows about it."""
        steps = [{**s, "t": round(max(0, s["t"] - job.began), 1)} for s in job.steps[-60:]]
        entry = {"at": job.began, "command": job.task, "steps": steps, "result": job.result, "status": job.status, "secs": round(job.ended - job.began, 1), "job": job.id, "files": job.files, "folder": job.folder}
        with self.lock:
            self.history = ([entry] + self.history)[:KEEP]
        write_json(self.history_path, self.history)
        self.send({"type": "history", "tasks": self.history})
        self.memory.note(job.task, job.result, job.status, steps)
        if job.status == "stopped":
            return
        self.agent.learn_about(job.task, job.result + (f" Files: {job.files[:5]}" if job.files else ""), "do this in the background")
        if job.status == "done":
            self._keep(job.result, {"title": job.title, "text": job.result, "view": None, **({"job": job.id, "files": len(job.files)} if job.files else {})})
        if not self.running and not self.asking and self.state["phase"] in ("idle", "research", "say"):
            if job.status == "error":
                return self.show("error", f"{job.title}: {job.result}", hold=10)
            self.ended_at, self.question, self.window_until = time.time(), persona.awaits(job.result), time.time() + AFTER_QUESTION
            self.idle()

    def came_true(self, watch):
        """What they were waiting for has happened."""
        self.agent.aside.append(f"what they waited for is true now: {watch.condition}")
        if watch.then:
            return self._afterwards(watch.then, watch.hwnd)
        end = time.time() + 60
        while (self.running or self.talking or self.asking) and time.time() < end:
            time.sleep(.05)
        self.say(quiet.cap(f"it’s time: {watch.condition}"), hold=20)

    # --- asking before a risky step ---------------------------------------------
    about, ask_until, asked_at, began, note, weighing = ("", ""), 0.0, 0.0, 0.0, "", 0

    job = None  # the background job that asks, or None when it is the step under way

    def confirm(self, reason, code="", job=None, over=lambda: False):
        """Ask before a risky step. They can say it in their own words, tap the talk key or click. No answer in time means no.
        job: a job in the background asks. Then no answer, or a new command instead of one, is None: it is asked again later."""
        with self.asking_now:
            if job and (self.running or self.talking):
                return None
            self.job = job
            try:
                return self._confirm(reason, code, over)
            finally:
                self.job = None

    def _confirm(self, reason, code, over):
        job, ended = self.job, over
        over = (lambda: self.running or ended()) if job else self.agent.hands.stop.is_set
        self.replies.forget()
        self.answered, self.about, self.note, self.weighing = None, (reason, code), "", 0
        self.asked_at, self.ask_until, self.asking = time.time(), time.time() + (TO_READ if code else TO_ALLOW), True
        if self.ears:
            self.ears.expecting = True
            self.ears.listen(self.listening)
        threading.Thread(target=self._ready, daemon=True).start()
        self._ask_view()
        while self.answered is None and self.asking and (time.time() < self.ask_until or self.talking or self.weighing) and not over():
            time.sleep(0.01)
        self.asking = False
        if self.ears:
            self.ears.expecting = False
            self.ears.listen(self.listening)
        if job:
            if not self.running:
                self.idle()
            return None if self.answered is None or ended() else self.answered
        return self.answered is True

    def _ready(self):
        try:
            self.agent.ready_to_ask()
        except (RuntimeError, OSError):  # then unusual answers are judged by their words alone
            pass

    def _ask_view(self, heard="", note=None):
        self.note = self.note if note is None else note
        (reason, code), key = self.about, self.cfg["talk_key"].title()
        hint = "Say yes or no, or what to change" if self.listening and self.ears else f"Hold {key} and say yes or no"
        self.show("asking", reason[0].upper() + reason[1:], self.note or hint, code=code, heard="… " + heard[-70:].split(" ", 1)[-1] if len(heard) > 72 else heard)

    def _weigh(self, rest):
        """Has a model work out what an unusual answer means. Nothing waits here."""
        self.replies.ask(rest, judge.asked(*self.about, self.command, rest, judge.on_a_call()))

    def _answered(self, kind, rest, forced):
        """They said something while Dive was asking."""
        early = self.began < self.asked_at + .2 and not forced  # they were talking already, so it is no answer to this
        if kind == "no":
            self.answered = False
        elif kind in ("yes", "weak") and not early:
            if kind == "weak" and not forced and not self.sure and judge.on_a_call():
                return self._ask_view(note="You’re on a call, so say “allow it”")
            self.answered = True
        elif kind == "later":
            self.ask_until = max(self.ask_until, time.time() + TO_ALLOW)
            self._ask_view(note="Take your time")
        elif kind == "reply" and rest:
            self.weighing += 1
            self._weigh(rest)
            threading.Thread(target=self._weighed, args=(rest, self.about), daemon=True).start()
        else:
            self._ask_view()

    def _instead(self, rest):
        """A job asked, and they said something else than yes or no: how to do it differently, which the job has to hear, or a new command."""
        if fast_actions(rest, self.agent.hands, None) or COMMAND.match(rest) and not re.search(r"\b(?:it|that|this|them|those|instead)\b", rest, re.I):
            self.agent.named, self.agent.by_name, self.agent.again, self.agent.mended, self.asking = True, True, "", "", False
            return self.submit(rest, heard=True)
        self.quiet.add(self.job.id, f"About what you wanted to do just now ({self.about[0]}): not like that. {rest}", "")  # a no opens no place
        self.answered = False

    def _weighed(self, rest, about):
        try:
            got = self.replies.answer(rest, 3.5)
            if not self.asking or self.about is not about or self.answered is not None:
                return
            meant, words = got or ("change" if CHANGE.match(rest) or COMMAND.match(rest) else "other", "")
            if meant in ("yes", "no"):
                self.answered = meant == "yes"
            elif meant == "change" and self.job:
                self._instead(rest)
            elif meant == "change":
                self.agent.named, self.agent.by_name, self.agent.again = True, True, ""
                self.submit(rest, heard=True)
            else:
                if meant == "answer":
                    self.ask_until = max(self.ask_until, time.time() + TO_ALLOW)
                self._ask_view(note=words if meant == "answer" and words else None)
        finally:
            self.weighing -= 1
