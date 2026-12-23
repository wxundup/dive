import sys, os, threading, unittest, win32gui
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import agent as A
from agent import Agent, fast_actions, lines_to_actions
from hands import parse_keys
from screen import View


class FakeHands:
    def find_app(self, name, strict=False):
        return name if name in ("spotify", "notepad", "calculator") else None

    def windows(self):
        return [(1, "Inbox - Mozilla Firefox"), (2, "Spotify Free")]


def fast(t):
    return fast_actions(t, FakeHands())


class Tests(unittest.TestCase):
    def test_fast_commands(self):
        self.assertEqual(fast("Next tab."), [{"a": "key", "k": "ctrl+tab"}])
        self.assertEqual(fast("Please open Spotify."), [{"a": "open", "app": "spotify"}])
        self.assertEqual(fast("Go to youtube.com."), [{"a": "url", "u": "youtube.com"}])
        self.assertEqual(fast("Press control shift T."), [{"a": "key", "k": "ctrl+shift+t"}])
        self.assertEqual(fast("Scroll down a lot"), [{"a": "scroll", "dy": -20}])

    def test_anything_longer_goes_to_haiku(self):
        for t in ("Open Spotify and play some jazz", "Close all the tabs about cats", "Undo the last change in Blender",
                  "Open the settings page", "Go back to the first email", "Press the blue button"):
            self.assertIsNone(fast(t), t)

    def test_a_bare_word_counts_as_the_action(self):
        self.assertEqual([x["a"] for x in lines_to_actions(['{"a":"key","k":"tab"}\ndone'])], ["key", "done"])
        self.assertEqual([x["a"] for x in lines_to_actions(["Done."])], ["done"])
        self.assertEqual([x["a"] for x in lines_to_actions(["I will open it now\n", '{"a":"done"}'])], ["prose", "done"])

    def test_telling_what_it_will_do_is_no_answer(self):
        for t in ("Starting a new 2048 game to reach 256.", "Attempting to eat ten apples in the snake game.", "I'll open it now", "Opening Wikipedia", "Okay, let me check"):
            self.assertTrue(A.ANNOUNCES.match(t), t)
        for t in ("Score is 420, past 256.", "Opening it needs a password", "Loading takes about a minute", "Today is Wednesday"):
            self.assertFalse(A.ANNOUNCES.match(t), t)
        for t in ("Done.", "Opened Mira's chat.", "All done", "Typed it."):
            self.assertTrue(A.CLAIMS.match(t), t)
        for t in ("Opened it, but the second page is missing", "Two reports are in this folder", "Set theory is a branch of mathematics that studies collections of objects and their relations"):
            self.assertFalse(A.CLAIMS.match(t), t)
        for t in ("play 2048 and try to get 256", "get my score over a thousand", "try to get ten apples eaten", "keep going until you win"):
            self.assertTrue(A.GOAL.search(t), t)
        for t in ("play some jazz", "get to the settings page", "open the game folder", "show me the score"):
            self.assertFalse(A.GOAL.search(t), t)

    def test_a_quick_fact_is_no_report(self):
        report = lambda t: bool(A.IN_DEPTH.search(t) or not (A.VISUAL.search(t) or A.ONE_FACT.search(t)))
        for t in ("look up how many cups that is", "what's the capital of Peru", "can you visualize how a voice assistant uses tokens", "check when the shop opens"):
            self.assertFalse(report(t), t)
        for t in ("research why cats purr and draw a diagram", "I want to know if creatine is safe for teenagers, look into it properly", "find studies about screen time and sleep", "what are the best electric cars", "what does the evidence say about fasting"):
            self.assertTrue(report(t), t)

    def test_actions_come_out_before_the_reply_ends(self):
        def chunks():
            yield '{"a":"key","k":"ctr'
            yield 'l+l"}\n{"a":"ty'
            raise AssertionError("read too far")
        self.assertEqual(next(lines_to_actions(chunks())), {"a": "key", "k": "ctrl+l"})

    def test_messy_output(self):
        out = list(lines_to_actions(['```json\n{"a":"wait"} {"a":"done"}\n```\nSure!\n{"a":"cli']))
        self.assertEqual([a["a"] for a in out], ["wait", "done", "bad"])

    def test_keys(self):
        self.assertEqual(parse_keys("ctrl+shift+t"), [0x11, 0x10, 0x54])
        self.assertEqual(parse_keys("ctrl++")[0], 0x11)
        with self.assertRaises(ValueError):
            parse_keys("banana")

    def test_risky_clicks_need_a_yes_even_if_the_model_does_not_say_so(self):
        agent = Agent.__new__(Agent)
        agent.view = View("", (1568, 882), (0, 0), 0.5, "", 0, [("button", "Delete forever", 0, 0, 100, 40), ("button", "Sort", 200, 0, 300, 40)])
        agent.eyes = type("E", (), {"name_at": lambda s, x, y: None})()
        self.assertTrue(agent._risk({"a": "click", "id": 0}, (50, 20)))
        self.assertTrue(agent._risk({"a": "click", "x": 25, "y": 10}, (50, 20)))
        self.assertIsNone(agent._risk({"a": "click", "id": 1}, (250, 20)))

    def test_the_live_name_wins_over_the_last_look(self):
        agent = Agent.__new__(Agent)
        agent.view = View("", (1568, 882), (0, 0), 0.5, "", 0, [("button", "Delete forever", 0, 0, 100, 40)])
        agent.eyes = type("E", (), {"name_at": lambda s, x, y: "Large"})()
        self.assertIsNone(agent._risk({"a": "click", "id": 0}, (50, 20)))  # a menu covers the button
        agent.eyes = type("E", (), {"name_at": lambda s, x, y: "Send now"})()
        agent.view.elements = [("button", "Sort", 0, 0, 100, 40)]
        self.assertTrue(agent._risk({"a": "click", "id": 0}, (50, 20)))  # the screen changed since the last look

    def test_a_control_is_clicked_by_name_only_when_there_is_exactly_one(self):
        v = View("", (1568, 882), (0, 0), 1, "", 0, [("button", "Save draft", 0, 0, 9, 9), ("button", "Edit", 0, 0, 9, 9), ("button", "Edit", 0, 0, 9, 9), ("text", "Total", 0, 0, 9, 9)])
        go = lambda t: fast_actions(t, FakeHands(), v)
        self.assertEqual(go("Click on the Save draft button."), [{"a": "click", "id": 0}])
        for t in ("Click edit", "Click total", "Click save", "Press the blue button"):
            self.assertIsNone(go(t), t)

    def test_a_head_start_is_used_only_for_the_same_words_and_window(self):
        front, A.win32gui = 7, type("G", (), {"GetForegroundWindow": staticmethod(lambda: front)})
        try:
            for said, hwnd, used in (("open the file.", 7, True), ("Open the file and print it", 7, False), ("Open the file", 8, False)):
                a = Agent.__new__(Agent)
                a.guessing, a.guessed = threading.Lock(), ("Open the file", View("", (1, 1), (0, 0), 1, "", hwnd), "replies", "brain")
                self.assertEqual(a._head_start(said)[0] == "replies", used, said)
            a.view = View("", (1, 1), (0, 0), 1, "", 8)
            self.assertTrue(a._moved({"a": "type", "text": "x"}))
            self.assertFalse(a._moved({"a": "key", "k": "volumeup"}))
        finally:
            A.win32gui = win32gui

    def test_coordinates_map_to_a_second_monitor(self):
        v = View("", (1568, 882), (-1920, 91), 1568 / 1920, "", 0)
        self.assertEqual(tuple(round(n) for n in v.to_screen(784, 441)), (-960, 631))


class OnlyTheMessage(unittest.TestCase):
    def test_what_is_said_to_dive_stays_out(self):
        for text, want in (("I'm running late to Mira, but don't send it yet", "I'm running late"), ("See you. Don't post it", "See you"), (" but don't send it yet", ""), ("call me and hold off sending it", "call me"),
                           ("I gave the keys to Sam", "I gave the keys to Sam"), ("the file is wrong so don't send it yet", "the file is wrong so don't send it yet"), ("Don't send it yet", "Don't send it yet"), ("I'm on my way to you", "I'm on my way to you")):
            self.assertEqual(A.only_message(text, ["Message Mira"]), want)


unittest.main()
