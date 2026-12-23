import os, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import plain
from screen import View


class Hands:
    def find_app(self, name, strict=False): return name if name in ("spotify", "notepad", "calculator") else None
    def windows(self): return [(1, "Inbox - Mozilla Firefox"), (2, "Spotify Free"), (3, "Reports - File Explorer")]


VIEW = View("", (1568, 882), (0, 0), 1, "Address book", 1, [("edit", "Name", 0, 0, 9, 9, "value=''"), ("edit", "Home city", 0, 0, 9, 9, ""), ("checkbox", "Newsletter", 0, 0, 9, 9, "off"), ("button", "Save", 0, 0, 9, 9, ""), ("edit", "Note", 0, 0, 9, 9, ""), ("edit", "Note", 0, 0, 9, 9, "")])
do = lambda t: plain.steps(t, Hands(), VIEW)


class Tests(unittest.TestCase):
    def test_numbers(self):
        for said, want in {"thirty seven times forty three point four": "37 times 43.4", "play twenty forty eight": "play 2048", "two hundred fifty six": "256", "one thousand two hundred and thirty four": "1234", "nineteen eighty four": "1984",
                           "twenty oh five": "2005", "seven point five": "7.5", "one of the files": "one of the files", "two or three": "two or three", "nine one one": "nine one one", "three four": "three four"}.items():
            self.assertEqual(plain.digits(said), want)

    def test_all_of_it_or_nothing(self):
        self.assertEqual(do("open calculator and calculate thirty seven times forty three point four"), [{"a": "open", "app": "calculator"}, {"a": "type", "text": "37*43.4\n"}])
        self.assertEqual([a["a"] for a in do("open notepad and then open spotify")], ["open", "open"])
        self.assertEqual(do("what's twelve times twelve"), [{"a": "say", "text": "12 × 12 = 144"}])
        self.assertEqual(do("search google for red pandas"), [{"a": "url", "u": "https://www.google.com/search?q=red+pandas"}])
        self.assertEqual(do("look up red pandas on Wikipedia")[0]["u"], "https://en.wikipedia.org/w/index.php?search=red+pandas")
        self.assertEqual(do("go to wikipedia please"), [{"a": "url", "u": "https://en.wikipedia.org"}])
        self.assertEqual(do("go to spotify free"), [{"a": "focus", "title": "Spotify Free"}])
        self.assertEqual(do("put Anna Smith in the name field"), [{"a": "type", "id": 0, "text": "Anna Smith", "clear": True}])
        self.assertEqual(do("turn on the newsletter"), [{"a": "click", "id": 2}])

    def test_a_doubt_goes_to_the_model(self):
        for t in ("open it", "open the other one", "open notepad and write a list", "search google for that", "google the same thing again", "turn off the newsletter", "put this in the name field", "put milk in the note", "open the budget", "open notepad if it is not open",
                  "open the calculator yeah no I'm on my computer", "go to the settings page", "what's this times four", "open spotify and play the focus mix", "put Oslo in the home city and Bergen in the name", "divide five by zero", "what's five over zero"):
            self.assertIsNone(do(t), t)


unittest.main()
