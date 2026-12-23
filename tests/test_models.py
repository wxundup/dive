"""Haiku, Sonnet, Opus, fast mode and auto, against a pretend Claude Code that speaks stream-json. No program is started."""
import json, os, queue, shutil, subprocess, sys, tempfile, threading, time, unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# --- the pretend program. It is in place before claude.py and agent.py are imported, however they import these.
EXE = os.path.join(tempfile.mkdtemp(), "claude.exe")
open(EXE, "wb").close()
STARTED, COUNT = [], [0]


class Fake:
    """How the pretend program behaves, and what it saw."""
    state, reason = "off", None  # what it says about fast mode when fast mode was asked for
    slow = 0.0  # how long starting takes

    @classmethod
    def reset(cls):
        cls.state, cls.reason, cls.slow = "off", None, 0.0
        STARTED.clear()


class Program:
    def __init__(self, args):
        time.sleep(Fake.slow)
        COUNT[0] += 1
        self.args, self.pid, self.returncode = list(args), 900000 + COUNT[0], None
        self.model, self.system = self.flag("--model"), self.flag("--system-prompt")
        self.fast = bool(json.loads(self.flag("--settings") or "{}").get("fastMode"))
        self.got = []  # the text of every message, without the connection check
        self.out = queue.Queue()
        self.stdin, self.stdout = self, iter(self.out.get, None)
        STARTED.append(self)

    def flag(self, name):
        return self.args[self.args.index(name) + 1] if name in self.args else None

    def say(self, **d):
        self.out.put(json.dumps(d, separators=(",", ":")) + "\n")

    def write(self, line):
        if self.returncode is not None:
            raise OSError("the program is gone")
        d = json.loads(line)
        if d["type"] != "user":
            return
        c = d["message"]["content"]
        text = c if isinstance(c, str) else "\n".join(p["text"] for p in c if p["type"] == "text")
        check = text.startswith("Connection check")
        if not check:
            self.got.append(text)
        # as the real one: without the opt-in it names that, with it whatever stands in the way
        state = Fake.state if self.fast else "off"
        reason = Fake.reason if self.fast else "sdk_opt_in_required"
        fast = {"fast_mode_state": state, **({"fast_mode_disabled_reason": reason} if reason and state == "off" else {})}
        reply = "done" if check else '{"a":"say","text":"%s"}\n{"a":"done"}\n' % self.word()
        self.say(type="system", subtype="init", model=self.model, **fast)
        self.say(type="stream_event", event={"type": "content_block_delta", "delta": {"type": "text_delta", "text": reply}})
        self.say(type="result", subtype="success", is_error=False, result=reply, usage={"speed": "fast" if state == "on" else "standard"}, **fast)

    def word(self):
        """A reply that can be told apart from every other: which program, which turn."""
        return f"The code word is zq{self.pid}n{len(self.got)}."

    def flush(self):
        pass

    def close(self):
        self.kill()

    def poll(self):
        return self.returncode

    def wait(self, timeout=None):
        return self.returncode

    def kill(self):
        if self.returncode is None:
            self.returncode = 1
            self.out.put(None)

    terminate = kill


def is_claude(args):
    return isinstance(args, (list, tuple)) and args and os.path.basename(str(args[0])).lower().startswith("claude")


RealPopen, real_run, real_which = subprocess.Popen, subprocess.run, shutil.which


class Popen(RealPopen):
    def __new__(cls, args, *a, **k):
        return Program(args) if is_claude(args) else super().__new__(cls)


def run(args, *a, **k):
    if isinstance(args, (list, tuple)) and args and args[0] == "taskkill":
        pid = int(args[args.index("/PID") + 1])
        for p in list(STARTED):
            if p.pid == pid:
                p.kill()
                return subprocess.CompletedProcess(args, 0)
    return real_run(args, *a, **k)


subprocess.Popen, subprocess.run = Popen, run
shutil.which = lambda name, *a, **k: EXE if str(name).lower().startswith("claude") else real_which(name, *a, **k)

import agent as A
import claude as C
import judge
from screen import View

HAIKU, SONNET, OPUS = "claude-haiku-5-5", "claude-sonnet-5-6", "claude-opus-5-6"
IDS = {"haiku": HAIKU, "sonnet": SONNET, "opus": OPUS}
LEVELS = {"quick": "haiku", "careful": "sonnet", "deep": "opus"}
REASONS = ("free", "preference", "extra_usage_disabled", "network_error", "unknown", "not_first_party", "disabled_by_env", "model_not_allowed", "sdk_opt_in_required", "pending")


def until(true, seconds=2.0):
    end = time.time() + seconds
    while not true() and time.time() < end:
        time.sleep(0.01)
    return true()


def alive():
    return [p for p in STARTED if p.returncode is None]


def talking_programs():
    """Those that hold a conversation: not the ones for the small questions of judge.py."""
    return [p for p in alive() if not any(p.system == s for s in (judge.PROMPT, judge.ALLOWED))]


def no_check():
    pass


def problem(b):
    f = getattr(b, "fast_problem", None) or C.fast_problem
    return f() if callable(f) else f


class Hands:
    def __init__(self):
        self.stop, self.expected, self.held_until, self.pressed = threading.Event(), None, 0, []

    def windows(self):
        return [(7, "Notes")]

    def find_app(self, name, strict=False):
        return None

    def __getattr__(self, name):  # begin, check, pause, key and the rest touch nothing
        return lambda *a, **k: self.pressed.append((name, a)) if name in ("key", "press") else None


class Screen(View):
    def picture(self, width=None):
        return "AAAA"


def view():
    return Screen("Notes", (1568, 882), (0, 0), 1, "", 7, [("button", f"Button {i}", 0, i * 50, 90, i * 50 + 40) for i in range(8)])


class Eyes:
    def look(self, *a, **k):
        return view()

    def __getattr__(self, name):
        return lambda *a, **k: None


class Front:
    GetForegroundWindow = staticmethod(lambda: 7)
    GetWindowText = staticmethod(lambda h: "Notes")


class Base(unittest.TestCase):
    def setUp(self):
        Fake.reset()
        self.swapped = {n: getattr(A, n) for n in ("Hands", "Eyes", "win32gui", "describe_screens", "screens", "screen_of", "is_elevated") if hasattr(A, n)}
        fakes = {"Hands": Hands, "Eyes": Eyes, "win32gui": Front, "describe_screens": lambda: "", "screens": lambda: [0], "screen_of": lambda h: 1, "is_elevated": lambda h: False}
        for n in self.swapped:
            setattr(A, n, fakes[n])
        self.open = []

    def tearDown(self):
        for x in self.open:
            x.close()
        for p in STARTED:
            p.kill()
        for n, v in self.swapped.items():
            setattr(A, n, v)

    # --- helpers
    def brain(self, tier="haiku", fast=False):
        b = C.Claude(tier, system="SYS", fast=fast)
        self.open.append(b)
        self.assertTrue(b.warm.wait(2), "never became ready")
        return b

    def program(self, b):
        return next(p for p in STARTED if p.pid == b.p.pid)

    def agent(self, model="haiku", fast=None):
        a = A.Agent(folder=tempfile.mkdtemp(), model=model)
        self.open.append(a)
        if fast is not None:
            a.use(model, a.gpt, fast)
        return a

    def task(self, a, words, level=None):
        """Run one command. Returns the program that answered it and the message it got."""
        if level:
            a.level = level
        before = {p.pid: len(p.got) for p in STARTED}
        result = a.run(words, view())
        took = [(p, m) for p in list(STARTED) for m in p.got[before.get(p.pid, 0):] if words in m and p.system != judge.PROMPT]
        self.assertTrue(took, f"no model was asked {words!r}; got back {result!r}")
        p, message = took[-1]
        self.assertIn(f"zq{p.pid}n", str(result), "the model's answer did not come back")
        return p, message


class TheCommandLine(Base):
    def test_each_tier_asks_for_its_own_model_and_effort(self):
        self.assertEqual(set(C.TIERS), set(IDS))
        for tier, model in IDS.items():
            with self.subTest(tier):
                self.assertIn(model, C.TIERS[tier].values())
                b = self.brain(tier)
                p = self.program(b)
                self.assertEqual((b.kind, p.model, p.fast), (tier, model, False))
                self.assertIn(p.flag("--effort"), C.TIERS[tier].values())
                self.assertEqual((p.flag("--tools"), p.flag("--setting-sources"), p.flag("--system-prompt")), ("", "", "SYS"), "the live model must get no tools and no settings of the user")

    def test_fast_is_asked_for_on_sonnet_and_opus_and_never_on_haiku(self):
        for tier, fast in (("haiku", False), ("sonnet", True), ("opus", True)):
            with self.subTest(tier):
                self.assertEqual(self.program(self.brain(tier, fast=True)).fast, fast)

    def test_the_old_name_still_means_haiku(self):
        b = A.Haiku(system="SYS")
        self.open.append(b)
        self.assertEqual((b.kind, self.program(b).model, self.program(b).fast), ("haiku", HAIKU, False))


class FastMode(Base):
    def test_every_reason_is_said_in_plain_words(self):
        Fake.state = "off"
        said = {}
        for reason in (*REASONS, "a_reason_added_next_year"):
            with self.subTest(reason):
                Fake.reason = reason
                text = problem(self.brain("opus", fast=True))
                self.assertIsInstance(text, str)
                self.assertTrue(8 < len(text) <= 160, f"a short sentence for Settings, got {text!r}")
                self.assertNotIn("—", text)
                self.assertNotIn("_", text, "the code name of the reason is not for people")
                said[reason] = text.lower()
        for reason, words in (("extra_usage_disabled", ("usage credit", "extra usage")), ("free", ("subscription", "credit", "plan")), ("preference", ("organi", "admin")),
                              ("network_error", ("network", "connect", "reach", "internet", "online", "offline")), ("model_not_allowed", ("model", "opus", "allow"))):
            with self.subTest(reason):
                self.assertTrue(any(w in said.get(reason, "") for w in words), f"{reason}: {said.get(reason)!r}")

    def test_a_pause_after_the_rate_limit_is_said_too(self):
        Fake.state, Fake.reason = "cooldown", None
        self.assertTrue(problem(self.brain("opus", fast=True)))

    def test_nothing_to_say_when_it_is_on(self):
        Fake.state, Fake.reason = "off", "extra_usage_disabled"
        self.brain("sonnet", fast=True)
        Fake.state, Fake.reason = "on", None
        self.assertIsNone(problem(self.brain("opus", fast=True)))

    def test_a_refusal_never_breaks_a_reply(self):
        for reason in REASONS:
            with self.subTest(reason):
                Fake.state, Fake.reason = "off", reason
                b = self.brain("sonnet", fast=True)
                for n in (1, 2):
                    self.assertIn(f"n{n}.", "".join(b.ask("hello", None, no_check)))
                self.assertTrue(b.alive())
                self.assertIsNone(b.error)

    def test_a_task_still_answers_when_fast_is_refused(self):
        Fake.state, Fake.reason = "off", "extra_usage_disabled"
        a = self.agent("opus", fast=True)
        p, _ = self.task(a, "tell me about the zebra wallet")
        self.assertEqual((p.model, p.fast), (OPUS, True))

    def test_switching_fast_on_and_off_does_not_keep_the_old_program(self):
        a = self.agent("opus")
        self.assertFalse(self.task(a, "tell me about apples")[0].fast)
        for fast, words in ((True, "tell me about pears"), (False, "tell me about plums")):
            a.use("opus", a.gpt, fast)
            p, _ = self.task(a, words)
            self.assertEqual((p.model, p.fast), (OPUS, fast))


class Choosing(Base):
    def test_a_named_model_answers_whatever_the_level(self):
        for tier, model in IDS.items():
            a = self.agent(tier)
            for level in LEVELS:
                with self.subTest(tier=tier, level=level):
                    self.assertEqual(self.task(a, f"tell me about {level} {tier}", level)[0].model, model)
            a.close()

    def test_auto_takes_the_tier_from_the_level(self):
        a = self.agent("auto")
        self.assertEqual(a.level, "quick")
        self.assertEqual(self.task(a, "tell me about apples")[0].model, HAIKU)
        for level, words in (("careful", "pears"), ("deep", "plums"), ("quick", "figs"), ("deep", "dates")):
            with self.subTest(level):
                p, _ = self.task(a, f"tell me about {words}", level)
                self.assertEqual((p.model, p.fast), (IDS[LEVELS[level]], False))

    def test_auto_with_fast_leaves_haiku_alone(self):
        a = self.agent("auto", fast=True)
        for level, fast in (("quick", False), ("careful", True), ("deep", True), ("quick", False)):
            with self.subTest(level):
                self.assertEqual(self.task(a, f"tell me about {level} things", level)[0].fast, fast)

    def test_going_back_to_a_tier_needs_no_cold_start(self):
        a = self.agent("auto")
        used = [self.task(a, f"tell me about thing {i}", level)[0] for i, level in enumerate(("quick", "deep", "quick", "deep", "quick"))]
        self.assertEqual(len({p.pid for p in used}), 2, "a warm program per tier should have been kept")

    def test_a_setting_nobody_knows_falls_back_to_haiku(self):
        for how in ("at the start", "later"):
            with self.subTest(how):
                a = self.agent("banana") if how == "at the start" else self.agent("haiku")
                a.use("banana", a.gpt, True)
                p, _ = self.task(a, "tell me about apples", "deep")
                self.assertEqual((p.model, p.fast), (HAIKU, False))
                a.close()

    def test_a_level_nobody_knows_falls_back_to_haiku(self):
        a = self.agent("auto")
        for level in ("banana", "", None):
            with self.subTest(level=level):
                a.level = level
                self.assertEqual(self.task(a, f"tell me about {level!r}")[0].model, HAIKU)


class Coherence(Base):
    """What one model did, the next one has to hear, once."""

    def times(self, p, words):
        return sum(m.count(words) for m in p.got)

    def reply(self, p, message):
        return f"zq{p.pid}n{p.got.index(message) + 1}."

    def test_there_and_back_again(self):
        a = self.agent("auto")
        h, m = self.task(a, "tell me about the zebra wallet", "quick")
        first = self.reply(h, m)
        o, m = self.task(a, "tell me about the copper lantern", "deep")
        self.assertIn("zebra wallet", m, "Opus does not know what was said before")
        self.assertIn(first, m, "Opus does not know what was answered before")
        second = self.reply(o, m)
        h2, m = self.task(a, "tell me about the velvet anchor", "quick")
        self.assertIn("copper lantern", m, "Haiku does not know what happened meanwhile")
        self.assertIn(second, m, "Haiku does not know what Opus answered")
        third = self.reply(h2, m)
        h3, _ = self.task(a, "tell me about the paper moon", "quick")
        self.assertEqual((self.times(h3, "copper lantern"), self.times(h3, second)), (1, 1), "told more than once")
        o2, m = self.task(a, "tell me about the iron kettle", "deep")
        for words in ("velvet anchor", third, "paper moon"):
            self.assertEqual(self.times(o2, words), 1, f"Opus must hear {words!r} exactly once")
        if o2 is o:
            self.assertEqual(self.times(o2, "zebra wallet"), 1, "it was told that the first time already")
        o3, _ = self.task(a, "tell me about the glass harbour", "deep")
        self.assertEqual((self.times(o3, "velvet anchor"), self.times(o3, "paper moon")), (1, 1), "told more than once")

    def test_three_tiers_in_turn_each_hear_the_others(self):
        a = self.agent("auto")
        self.task(a, "tell me about the zebra wallet", "quick")
        s, m = self.task(a, "tell me about the copper lantern", "careful")
        self.assertIn("zebra wallet", m)
        o, m = self.task(a, "tell me about the velvet anchor", "deep")
        self.assertEqual((m.count("zebra wallet"), m.count("copper lantern")), (1, 1))
        s2, _ = self.task(a, "tell me about the paper moon", "careful")
        self.assertEqual(self.times(s2, "velvet anchor"), 1)

    def test_what_dive_did_itself_is_heard_by_the_next_model(self):
        a = self.agent("auto")
        h, _ = self.task(a, "tell me about the zebra wallet", "quick")
        a.level = "quick"
        a.run("next tab", view())  # done without any model
        o, m = self.task(a, "tell me about the copper lantern", "deep")
        self.assertIn("next tab", m.lower())
        o2, _ = self.task(a, "tell me about the velvet anchor", "deep")
        self.assertEqual(sum(x.lower().count("next tab") for x in o2.got), 1)

    def test_changing_the_model_in_settings_keeps_the_talk(self):
        a = self.agent("haiku")
        self.task(a, "tell me about the zebra wallet")
        a.use("sonnet", a.gpt)
        self.assertIn("zebra wallet", self.task(a, "tell me about the copper lantern")[1])
        a.use("opus", a.gpt)
        m = self.task(a, "tell me about the velvet anchor")[1]
        self.assertIn("zebra wallet", m)
        self.assertIn("copper lantern", m)


class Programs(Base):
    def few(self):
        self.assertTrue(until(lambda: len(talking_programs()) <= 3), f"{[p.model for p in talking_programs()]} are all running")

    def test_never_more_than_three_and_none_left_at_the_end(self):
        a = self.agent("auto")
        n = 0
        for model, fast in (("auto", False), ("auto", True), ("opus", True), ("haiku", False), ("sonnet", False), ("auto", False)):
            a.use(model, a.gpt, fast)
            for level in ("quick", "careful", "deep", "quick"):
                n += 1
                self.task(a, f"tell me about thing {n}", level)
                self.few()
        a.renamed()
        time.sleep(0.1)
        self.few()
        a.close()
        self.assertTrue(until(lambda: not alive()), f"left running: {[p.model for p in alive()]}")

    def test_closing_while_one_is_still_starting_leaves_none(self):
        a = self.agent("haiku")
        Fake.slow = 0.1
        a.use("auto", a.gpt)
        time.sleep(0.02)
        a.close()
        time.sleep(0.6)
        self.assertEqual([p.model for p in alive()], [])


class SmallQuestions(Base):
    def test_they_stay_on_haiku_whatever_model_is_picked(self):
        for model in ("haiku", "sonnet", "opus", "auto"):
            with self.subTest(model):
                a = self.agent(model, fast=True)
                a.level = "deep"
                a.ready_to_ask()
                for ask, words in ((a.who_for, f"is this for you {model}"), (a.answer_to, f"yes go ahead {model}")):
                    ask(words)
                    took = [p for p in STARTED if any(words in m for m in p.got)]
                    self.assertEqual([(p.model, p.fast) for p in took], [(HAIKU, False)])
                a.close()
                self.assertTrue(until(lambda: not alive()), f"left running: {[p.model for p in alive()]}")

    def test_many_small_questions_reuse_their_programs(self):
        a = self.agent("opus")
        for i in range(6):
            a.who_for(f"words {i}")
            a.answer_to(f"reply {i}")
        for s in (judge.PROMPT, judge.ALLOWED):
            self.assertEqual(sum(p.system == s for p in STARTED), 1)


if __name__ == "__main__":
    unittest.main()
