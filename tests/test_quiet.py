"""How Core deals with work in the background, conditions, memory, the size of the model and the second look at steps. No model, no network, nothing on the screen."""
import os, sys, tempfile, threading, time, unittest
sys.path.insert(0, os.environ.get("DIVE") or os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import agent, background, core as C, decide, quiet
from hands import Stopped

agent.has_claude = C.has_claude = lambda: True
agent.Agent._refill = lambda self, asking=False: None
agent.Agent.ready_to_ask = lambda self: None


def until(what, limit=4):
    end = time.time() + limit
    while not what() and time.time() < end:
        time.sleep(.01)
    return bool(what())


class Base(unittest.TestCase):
    def setUp(self):
        self.events, folder = [], tempfile.mkdtemp(prefix="dive_q_")
        C.write_json(os.path.join(folder, "config.json"), {"model": "auto", "decider": "off"})
        background._Work.run = lambda work: work.over.wait(20)  # jobs that do nothing until they are told to end
        background._Work.add = lambda work, text, theirs=None: (self.told.append(text), not work.over.is_set())[1]
        self.told, self.ran = [], []
        self.c = c = C.Core(self.events.append, folder=folder, listen=False)
        c._down, c._ready = lambda vk: False, lambda: None
        c.surroundings = lambda: ""
        c.agent.run = lambda text, view=None: self.ran.append((text, c.agent.level)) or "Done"
        c._next_step = lambda: ""

    def tearDown(self):
        self.c.close()

    def says(self):
        return [e["text"] for e in self.events if e["type"] == "state" and e["phase"] == "say"]


class Background(Base):
    def test_goes_there_when_they_say_so(self):
        for text in ("in the background, sort my notes by topic", "sort my notes by topic in the background", "and in the background find three cheap printers", "use background mode to sort my notes by topic"):
            self.c.submit(text)
        self.assertEqual(len(self.c.quiet.live()), 4)
        self.assertEqual(self.ran, [])
        self.assertTrue(all(j.model == "claude-opus-5-6" for j in self.c.quiet.live()))

    def test_other_backgrounds_stay_with_dive(self):
        for text in ("play some jazz in the background", "make the background blue", "remove the background of this picture", "close the apps in the background"):
            self.c.submit(text)
            self.assertTrue(until(lambda: not self.c.running))
        self.assertEqual(self.c.quiet.live(), [])
        self.assertEqual(len(self.ran), 4)

    def test_mode(self):
        self.c.submit("switch to background mode")
        self.assertTrue(self.c.settings_event()["settings"]["behind"])
        self.c.submit("sort my notes by topic")
        self.assertEqual(len(self.c.quiet.live()), 1)
        self.c.submit("louder")  # done at once, also now
        self.assertTrue(until(lambda: self.ran))
        self.c.submit("no only the ones from this year")
        self.assertEqual(self.told, ["no only the ones from this year"])
        self.c.submit("back to normal mode")
        self.assertFalse(self.c.quiet.on)
        self.assertTrue(until(lambda: not self.c.running))
        self.c.submit("sort my notes by topic")
        self.assertTrue(until(lambda: len(self.ran) == 2))

    def test_about_a_job(self):
        self.c.submit("sort my notes by topic in the background")
        self.c.submit("how is the background job going")
        self.assertIn("Sort my notes by topic", self.says()[-1])
        self.c.submit("tell the background task to skip the old ones")
        self.assertEqual(self.told, ["skip the old ones"])
        self.c.submit("stop the background job")
        self.assertEqual(self.c.quiet.live(), [])
        self.assertEqual(self.ran, [])

    def test_a_sentence_in_parts_is_one_job(self):
        self.c.submit("in the background find three printers", along=True, last=False, heard=True)
        self.c.submit("and compare what they cost", along=True, last=True, heard=True)
        self.assertEqual((len(self.c.quiet.live()), self.told), (1, ["and compare what they cost"]))

    def ask(self):
        self.c.submit("sort my notes by topic in the background")
        job, out = self.c.quiet.live()[0], []
        job.status = "asking"
        t = threading.Thread(target=lambda: out.append(self.c.quiet._ask(f"Delete two files (for “{job.title}”)", "")), daemon=True)
        t.start()
        self.assertTrue(until(lambda: self.c.asking))
        return job, out

    def test_question_yes(self):
        _, out = self.ask()
        self.c.answer(True)
        self.assertTrue(until(lambda: out) and out[0])

    def test_question_no(self):
        _, out = self.ask()
        self.c.answer(False)
        self.assertTrue(until(lambda: out))
        self.assertFalse(out[0])

    def test_question_steps_aside_and_waits(self):
        """Something else they want done comes first. No answer never becomes a no."""
        job, out = self.ask()
        go = threading.Event()
        self.c.agent.run = lambda text, view=None: go.wait(3) and "Done"
        self.c._instead("open the calculator")
        self.assertTrue(until(lambda: not self.c.asking))
        self.assertEqual(out, [])
        go.set()
        self.assertTrue(until(lambda: self.c.asking))  # it comes back by itself, once
        self.c.ask_until = 0
        self.assertTrue(until(lambda: job.id in self.c.quiet.parked))
        self.assertFalse(self.c.asking)
        self.assertEqual(out, [])
        self.c.open_job(job.id)
        self.assertTrue(until(lambda: self.c.asking))
        self.c.answer(True)
        self.assertTrue(until(lambda: out) and out[0])

    def test_question_with_a_change(self):
        _, out = self.ask()
        self.c._instead("put them in the archive instead")
        self.assertTrue(until(lambda: out))
        self.assertFalse(out[0])
        self.assertIn("put them in the archive instead", self.told[-1])

    def test_question_goes_when_the_job_is_stopped(self):
        job, out = self.ask()
        self.c.stop_job(job.id)
        self.assertTrue(until(lambda: out and not self.c.asking))
        self.assertFalse(out[0])

    def test_result(self):
        self.c.submit("sort my notes by topic in the background")
        job = self.c.quiet.live()[0]
        job.status, job.result, job.files, job.ended = "done", "Sorted into four topics.", ["C:/x/notes.md"], time.time()
        self.c.quiet._done(job)
        self.assertEqual(self.c.state["card"]["job"], job.id)
        self.assertEqual(self.c.history[0]["result"], "Sorted into four topics.")
        self.assertIn("Sorted into four topics", self.c.agent.news[-1])

    def test_stopped_job_is_no_news(self):
        self.c.submit("sort my notes by topic in the background")
        self.c.quiet.stop(self.c.quiet.live()[0].id)
        self.assertIsNone(self.c.kept)
        self.assertEqual(self.c.history[0]["status"], "stopped")

    def test_silent_while_they_work(self):
        self.c.submit("sort my notes by topic in the background")
        job, self.c.running = self.c.quiet.live()[0], True
        before = len([e for e in self.events if e["type"] == "state"])
        job.status, job.result, job.ended = "done", "Ready.", time.time()
        self.c.quiet._done(job)
        self.assertEqual(len([e for e in self.events if e["type"] == "state"]), before)
        self.c.running = False


class Conditions(Base):
    def setUp(self):
        super().setUp()
        self.shown, self.asked = "Exporting 40%", []
        quiet.Reader.__call__ = lambda r, hwnd, name: self.shown
        quiet.win32gui = type("Win", (), {"IsWindow": staticmethod(lambda h: True)})
        decide.WATCH, quiet.SLOWER = .05, .05
        self.c.agent.who_for = lambda text, prompt: (self.asked.append(text), "yes" if "finished" in text.split("\n", 1)[1] else "no")[1]

    def test_waits_then_does_it(self):
        self.c.quiet.when("the export is finished", "close the window", 1, "Editor")
        self.assertTrue(until(lambda: self.asked))
        time.sleep(.3)
        self.assertEqual((self.ran, len(self.asked)), ([], 1))  # nothing changed, so nobody is asked again
        self.shown = "Export finished"
        self.assertTrue(until(lambda: self.ran))
        self.assertEqual(self.ran[0][0], "close the window")
        self.assertEqual(self.c.quiet.watches, [])

    def test_only_tells(self):
        self.shown = "Export finished"
        self.c.quiet.when("the export is finished", "tell me", 1, "Editor")
        self.assertTrue(until(lambda: any("the export is finished" in s for s in self.says())))
        self.assertEqual(self.ran, [])

    def test_can_be_stopped(self):
        self.c.quiet.when("the export is finished", "close the window", 1, "Editor")
        self.c.stop_job(self.c.quiet.watches[0].id)
        self.shown = "Export finished"
        time.sleep(.8)
        self.assertEqual(self.ran, [])

    def test_no_answer_is_no_yes(self):
        def down(text, prompt):
            raise RuntimeError("no model")
        self.c.agent.who_for = down
        self.shown = "Export finished"
        self.c.quiet.when("the export is finished", "close the window", 1, "Editor")
        time.sleep(1)
        self.assertEqual((self.ran, len(self.c.quiet.watches)), ([], 1))


class Sizes(Base):
    def test_level(self):
        self.assertEqual(self.c._level("open the calculator"), "quick")
        self.assertEqual(self.c._level("compare these two offers and tell me which one is better"), "careful")  # without the decision model
        self.c._reading = lambda rest, wait=.6: decide.Reading(1, 1, "none", "deep", 0)
        self.assertEqual(self.c._level("compare these two offers and tell me which one is better"), "deep")
        self.c.cfg["model"] = "haiku"
        self.assertEqual(self.c._level("compare these two offers and tell me which one is better"), "quick")

    def test_decision_model_alone_never_makes_a_yes_while_the_judge_says_no(self):
        self.c.judge.ask("turn your music down", "x")
        box = self.c.judge.asked["turn your music down"]
        box[0].wait(2)
        box[1] = False
        self.c.readings.asked["turn your music down"] = [threading.Event(), decide.Reading(.97, 1, "none", "quick", 0), time.time()]
        self.assertIs(self.c._meant("turn your music down"), False)


class Remembering(Base):
    def test_by_voice(self):
        self.c.submit("remember that I like short emails")
        self.assertIn("short emails", self.c.memory.brief())
        self.c.submit("what do you know about me")
        self.assertIn("short emails", self.says()[-1])
        self.c.submit("forget everything you know about me")
        self.assertEqual(self.c.memory.brief(), "")
        self.assertEqual(self.ran, [])

    def test_a_reminder_and_calling_off_are_not_memory(self):
        for text in ("remember when we did the budget", "forget it", "forget the last one"):
            self.c.submit(text)
            until(lambda: not self.c.running)
        self.assertEqual(self.c.memory.shown()["about"] + self.c.memory.shown()["habits"], [])
        self.assertEqual(len(self.ran), 3)

    def test_off(self):
        self.c.set({"memory": False})
        self.c.submit("remember that I like short emails")
        self.assertEqual(self.c.memory.shown()["habits"], [])

    def test_brings_up_what_is_open_once(self):
        now = time.time()
        self.c.memory.d["recent"] = [{"text": "editing the spring newsletter", "at": now - 90000, "open": True}]
        self.c.memory._save()
        self.c._heard("wake", "", False, False)
        self.assertIn("spring newsletter", self.says()[-1])
        self.assertTrue(self.c.question)
        self.c.ended_at = 0
        self.c._heard("wake", "", False, False)
        self.assertEqual(self.c.state["phase"], "listening")


class Settings(Base):
    def test_only_what_exists(self):
        self.c.set({"model": "opus", "fast": True, "background_model": "sonnet", "decider": "jev", "memory": False})
        self.assertEqual([self.c.cfg[k] for k in ("model", "fast", "background_model", "decider", "memory")], ["opus", True, "sonnet", "jev", False])
        self.assertEqual(self.c.decider.model, decide.JEV)
        for bad in ({"model": "gpt-2"}, {"fast": "yes"}, {"background_model": "haiku"}, {"decider": "x"}, {"memory": 1}):
            before = dict(self.c.cfg)
            self.c.set(bad)
            self.assertEqual(self.c.cfg, before)


class Waiting(Base):
    """What waits for a condition: how it is called off, what counts as new, and what happens when it is time."""

    def watch(self, condition="the export is done", then="close the window", hwnd=0):
        quiet.Quiet._wait, was = (lambda q, w: w.over.wait(20)), quiet.Quiet._wait
        try:
            self.c.quiet.when(condition, then, hwnd, "Exporter")
        finally:
            quiet.Quiet._wait = was
        return self.c.quiet.watches[-1]

    def test_called_off_in_words(self):
        for text in ("stop waiting for that", "cancel the timer", "don't close it anymore", "never mind", "actually forget it", "no need to watch it"):
            self.watch()
            self.c.submit(text)
            self.assertEqual(self.c.quiet.watches, [], text)
        self.assertEqual(self.ran, [])

    def test_other_words_leave_it(self):
        w = self.watch()
        for text in ("don't send it", "close the other window", "open the calculator"):
            self.c.submit(text)
            self.assertTrue(until(lambda: not self.c.running))
            self.assertEqual(self.c.quiet.watches, [w], text)
        w.began -= quiet.RECENT + 1
        self.assertFalse(self.c.quiet.unwait("never mind"))

    def test_does_not_answer_an_open_question(self):
        self.c.asking = True
        threading.Thread(target=self.c._afterwards, args=("send it",), daemon=True).start()
        time.sleep(.3)
        self.assertEqual((self.ran, getattr(self.c, "answered", None) is True), ([], False))
        self.c.asking = False
        self.assertTrue(until(lambda: self.ran))

    def test_times(self):
        now = time.mktime((2026, 12, 23, 15, 20, 0, 0, 0, -1))
        clock = lambda c: (d := quiet.due(c, now)) and time.strftime("%d %H:%M", time.localtime(d))
        for c, want in (("in ten minutes", "23 15:30"), ("10 mins have passed", "23 15:30"), ("an hour and a half", "23 16:50"), ("it's half past three", "23 15:30"), ("it is 5 pm", "23 17:00"), ("it is five", "23 17:00"), ("17:01", "23 17:01"), ("at 9 am", "24 09:00")):
            self.assertEqual(clock(c), want, c)
        for c in ("the download is done", "five people joined", "3 files are there", "Mira answers at five"):
            self.assertIsNone(quiet.due(c, now), c)

    def run_with(self, condition, screens, true, there=True):
        """Waits with made-up screens. Returns (came true, what was judged)."""
        judged, came, screens, w = [], [], list(screens), quiet.Watch(condition, "close it", 1, "Chat")
        reader = lambda *_: screens.pop(0) if len(screens) > 1 else screens[0]
        self.c.quiet._true = lambda w, shown: (judged.append(shown), true(shown))[1]
        self.c.came_true = came.append
        self.c.quiet.watches, keep = [w], (quiet.Reader, quiet.decide.WATCH, quiet.SLOWER, quiet.win32gui.IsWindow)
        quiet.Reader, quiet.decide.WATCH, quiet.SLOWER, quiet.win32gui.IsWindow = (lambda: reader), .02, .02, (lambda h: there)
        try:
            t = threading.Thread(target=self.c.quiet._wait, args=(w,), daemon=True)
            t.start()
            t.join(1.2)
            w.over.set()
            t.join(2)
        finally:
            quiet.Reader, quiet.decide.WATCH, quiet.SLOWER, quiet.win32gui.IsWindow = keep
        return bool(came), judged

    def test_an_old_message_is_no_answer(self):
        came, judged = self.run_with("Sam answers", ["You: coming?\nSam: hello, 3 days ago"], lambda s: "Sam" in s)
        self.assertEqual((came, judged), (False, []))
        came, judged = self.run_with("Sam answers", ["Sam: hello, 3 days ago", "Sam: hello, 3 days ago\nSam: on my way"], lambda s: "on my way" in s)
        self.assertTrue(came)
        self.assertNotIn("3 days ago", judged[0])

    def test_a_closed_window(self):
        self.assertTrue(self.run_with("the game is closed", ["x"], lambda s: False, there=False)[0])
        self.assertFalse(self.run_with("the export is done", ["x"], lambda s: False, there=False)[0])
        self.assertTrue(any("closed" in s for s in self.says()))

    def test_a_wrong_no_is_looked_at_again(self):
        times, was = [], time.time
        came, judged = self.run_with("the export is done", ["exported"], lambda s: False)
        self.assertEqual(len(judged), 1)  # not over and over either


class Forgetting(Base):
    def test_by_voice(self):
        m = self.c.memory
        self.assertTrue(m.remember("Ysolde is my editor") and m.remember("I write in Scrivener"))
        self.c.submit("forget about Ysolde")
        self.assertNotIn("Ysolde", str(m.shown()))
        self.c.submit("forget about Marten")
        self.assertIn("I had nothing about that", self.says())
        m.note("write a page about whales", "Done", "done", [])
        self.c.submit("don't remember that")
        self.assertEqual(m.pending, [])
        self.c.submit("forget everything you know about me")
        self.assertEqual(m.shown()["about"] + m.shown()["habits"], [])
        self.assertEqual(self.ran, [])

    def test_private_things_are_not_kept(self):
        for fact in ("my locker combination is 12 30 8", "the code for the shed is 4411", "my salary is 3000 a month", "I take antibiotics until Friday", "the wifi key is heron", "my pass is heron99"):
            self.assertEqual(self.c.memory.remember(fact), "", fact)
        self.assertTrue(self.c.memory.remember("my favourite color combination is teal and grey"))


class SmallOrNot(Base):
    def test_small_is_what_needs_no_thought(self):
        for text in ("open my email", "open the code editor", "scroll down a bit", "type hello there", "can you pause the music"):
            self.assertTrue(C.Core._plainly_small(text), text)
        for text in ("make me a budget for next month", "refactor this function and add tests", "open my notes and rewrite them", "write a reply to Mira", "why is this red"):
            self.assertFalse(C.Core._plainly_small(text), text)
            self.assertEqual(self.c._level("make me a budget for next month"), "careful")

    def test_talk_goes_to_the_better_colleague(self):
        for text in ("I have to plan the team lunch and my head is empty", "Friday I guess", "I'm not sure about that"):
            self.assertEqual(self.c._level(text), "careful", text)
        for text in ("open the calculator", "click the second one", "make it louder", "louder"):
            self.assertEqual(self.c._level(text), "quick", text)

    def test_a_harder_part_gets_a_better_model(self):
        a = self.c.agent
        a.later.append("")
        a.hear("then rewrite them as a report", True)
        self.assertEqual(a.parts, [])
        self.assertEqual(a.take_steers(), ["then rewrite them as a report"])
        self.assertEqual(a.later, [])


if __name__ == "__main__":
    unittest.main()
