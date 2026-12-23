import os, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import wake
from intent import decide, hailed


class Tests(unittest.TestCase):
    def tearDown(self): wake.use(wake.DEFAULT)
    def named(self, *phrases): wake.use([{"say": p, "heard": []} for p in phrases])

    def test_another_phrase(self):
        self.named("Hey Jarvis")
        for t in ("Hey Jarvis, open Notepad.", "Jarvis, open Notepad", "Hey Jervis open Notepad", "Hey Jar vis, open Notepad", "So anyway. Hey Jarvis, open Notepad", "OK Jarvis open Notepad"):
            self.assertEqual(hailed(t), (2, "open Notepad"), t)
        for t in ("Hey Dive, open Notepad", "Hey Travis, open the door", "I told Jarvis to open it", "The service was good", "Open Notepad"):
            self.assertEqual(hailed(t)[0], 0, t)
        self.assertEqual(decide("Hey Jarvis.")[0], "wake")

    def test_one_everyday_word(self):
        self.named("Assistant")
        for t, rest in (("Assistant, open Notepad.", "open Notepad"), ("assistant what does this say", "what does this say"), ("Assistant.", ""), ("Assistant stop", "stop"), ("Assistant, my screen is too dark", "my screen is too dark")):
            self.assertEqual(hailed(t), (2, rest), t)
        self.assertEqual(hailed("Assistant coaches get paid less")[0], 1)
        for t in ("The assistant manager called", "I need an assistant to open the door", "assist me"):
            self.assertEqual(hailed(t)[0], 0, t)

    def test_two_words_count_anywhere(self):
        self.named("Invoking Computer")
        self.assertEqual(hailed("okay so invoking computer, open Notepad"), (2, "open Notepad"))
        self.assertEqual(hailed("Computer, open Notepad")[0], 0)

    def test_several_phrases_and_learned_spellings(self):
        wake.use([{"say": "Hey Dive", "heard": []}, {"say": "Zorblax", "heard": ["zor blacks", "so black"]}])
        for t in ("Hey Dive, open Notepad", "Zorblax, open Notepad", "Zor blacks open Notepad", "So black, open Notepad"):
            self.assertEqual(hailed(t), (2, "open Notepad"), t)

    def test_what_cannot_be_a_phrase(self):
        for p in ("", "  ", "stop", "Hey", "ok", "up", "yes", "one two three four five", "R2D2", "Hey go"):
            self.assertTrue(wake.problem(p), p)
        for p in ("Hey Jarvis", "Computer", "assistant", "Zorblax", "Invoking Computer", "Oi Max"):
            self.assertIsNone(wake.problem(p), p)
        self.assertTrue(wake.problem("hey jarvis", ["Hey Jarvis"]))


if __name__ == "__main__": unittest.main()
