import os, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from intent import unfinished, FIX, instructs, interrupts, step_end, decide, silence_needed


class Tests(unittest.TestCase):
    def check(self, cases, **state):
        for text, want in cases.items():
            got = decide(text, **state)
            self.assertEqual(got[0] if isinstance(want, str) else got, want, f"{text!r} {state}")

    def test_the_name_is_needed_when_idle(self):
        self.check({"Hey Dive, open Notepad.": ("command", "open Notepad"), "Dive, scroll down": ("command", "scroll down"),
                    "Hey Dave, open Notepad": ("command", "open Notepad"), "Hey Dive.": "wake", "Open Notepad": "ignore",
                    "Sorry about that. Hey Dive, next tab": ("command", "next tab"),
                    "I was talking to Dave about the drive yesterday": "ignore", "Dave open the door": "ignore",
                    "We should dive into it": "ignore", "": "ignore"})

    def test_a_running_task_can_be_corrected_without_the_name(self):
        self.check({"No, use the other browser": ("command", "No, use the other browser"), "Actually, make it Lisbon": "command",
                    "And then save it": "command", "I meant the second one": "command", "Stop": "stop", "Never mind.": "stop",
                    "Stop, wait": "stop", "Stop the timer app": "command", "the weather in Paris was lovely": "ignore"}, running=True)

    def test_the_window_after_a_task(self):
        self.check({"No, the other one": "command", "Close it": "command", "blue looks nice": "ignore"}, window=True)
        self.check({"The blue one": "command"}, window=True, question=True)

    def test_talk_after_a_task_is_not_a_command(self):
        self.check({t: "ignore" for t in ("And", "Oh, nice", "I have", "It just did that", "Okay, it's a shame", "is really doing it")}, window=True)
        self.check({t: "command" for t in ("now do that on the other site", "again", "a bit lower", "same for the next one", "and then save it", "do it once more")}, window=True)

    def test_a_loose_end_is_not_a_command_yet(self):
        for t in ("And", "And then", "I have", "Open the", "go to", "So I", "okay", "type in", "Hey Dive, put"):
            self.assertTrue(unfinished(t), t)
        for t in ("turn it on", "zoom in", "scroll down", "undo", "open Notepad", "turn that on", "the blue one", "close it"):
            self.assertFalse(unfinished(t), t)

    def test_allowing_and_refusing_in_their_own_words(self):
        for t in ("Allow it", "Yes, go ahead", "Yeah, go for it.", "Yep, that's fine, send it", "sure, why not", "approve", "I accept", "okay do it", "looks good to me", "you can delete them", "Run the script.", "that works", "please do", "hey Dive, go ahead"):
            self.assertEqual(decide(t, asking=True, running=True)[0], "yes", t)
        for t in ("No", "Nah.", "Nah, don't send that", "Cancel", "deny it", "reject that", "Don't you dare", "absolutely not", "not now", "no, no, no", "please don't", "never mind", "leave it", "stop"):
            self.assertEqual(decide(t, asking=True, running=True)[0], "no", t)
        self.check({"Yes": "weak", "yeah": "weak", "mhm": "weak", "Hold on, let me read it": "later"}, asking=True, running=True)

    def test_anything_with_more_in_it_is_no_plain_answer(self):
        self.check({t: "reply" for t in ("No, make it Saturday", "yes but change the title first", "No, send it to Maya instead", "yeah no", "no go ahead", "who is that for", "don't send it to Mira, send it to Dana",
                                         "yeah I told him yesterday", "I said yes to her last week", "okay so what's for dinner")}, asking=True, running=True)

    def test_no_to_a_closing_question(self):
        self.check({"No": "no", "nah": "no", "no thanks": "no", "no, the other one": "command"}, window=True, question=True)

    def test_someone_else_by_name(self):
        self.check({"Hey Josh, open your Discord real quick": "ignore", "yo Dana send me that file": "ignore"}, window=True)

    def test_modes(self):
        self.check({"Open Notepad": "command", "Play some jazz": "command", "I love this song": "ignore"}, mode="open")
        self.check({"Open Notepad": "ignore"}, mode="key")
        self.check({"Open Notepad": "command", "what time is it": "command"}, mode="key", forced=True)

    def test_unfinished_sentences_get_longer(self):
        self.assertGreater(silence_needed("Open Notepad and"), silence_needed("Open Notepad"))
        for t in ("Hey Dive", "No", "Hey Dive, actually", "I mean"):
            self.assertGreater(silence_needed(t), 1, t)
        self.assertLess(silence_needed("No, the other one"), 1)



class WhileTalking(unittest.TestCase):
    def end(self, text, pause=0, start=0):
        w = text.split(); e = step_end(w, start, pause); return " ".join(w[start:e])

    def test_a_step_is_finished_when_the_next_one_begins(self):
        self.assertEqual(self.end("put Anna Smith in the name field, then turn on"), "put Anna Smith in the name field,")
        self.assertEqual(self.end("open notepad and then write a list"), "open notepad")
        self.assertEqual(self.end("set the size to large put Lisbon in", pause=5), "set the size to large")

    def test_what_is_not_ready_waits(self):
        for t in ("put Anna Smith in the name field", "open notepad and", "open notepad and then write", "if it is raining, open the weather",
                  "don't save it, open notepad now", "I have three things for you, open notepad", "write Lisbon in the city field, no wait, make it Oslo"):
            self.assertEqual(self.end(t), "", t)

    def test_a_ban_interrupts_only_if_it_touches_the_task(self):
        self.assertFalse(interrupts("but don't save it", "put Anna in the name field"))
        self.assertTrue(interrupts("but don't save it", "write a list and save it"))
        self.assertTrue(interrupts("no, the other one", "open the file"))
        self.assertTrue(instructs("and then turn on the lights"))
        self.assertFalse(instructs("I'm filling in this form"))

    def test_only_corrections_interrupt(self):
        for t in ("no, the other one", "but don't save it", "actually make it blue", "wait"):
            self.assertTrue(FIX.match(t), t)
        for t in ("and then save it", "open notepad", "turn it off"):
            self.assertFalse(FIX.match(t), t)

    check = Tests.check

    def test_also_called_skydive(self):
        self.check({"Skydive Open File Explorer": ("command", "Open File Explorer"), "Hey Skydive, what's on my screen": "command", "Hey sky dive, open Notepad": ("command", "open Notepad"),
                    "Skydive is really good at that": "ignore", "we should go and skydive this summer": "ignore", "skydiving looks fun": "ignore"})


unittest.main()
