import os, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from nemotron import Nemotron, find, listing, steps
from screen import View
V = View("", (900, 900), (0, 0), 1, "Profile", 0, [("edit", "Name", 0, 0, 9, 9, "value='Bob'"), ("checkbox", "Dark mode", 0, 20, 9, 29, "on"), ("button", "Save draft", 0, 40, 9, 49),
    ("item", "Björk: Jóga", 0, 60, 9, 69), ("combobox", "Size", 0, 80, 9, 89, "value='Small'"), ("tab", "Inbox (3)", 0, 90, 9, 99), ("edit", "Message Maya", 0, 100, 9, 109), ("button", "Delete all", 0, 110, 9, 119)])
def go(*s, command="x", talking=False): return list(steps(s, V, command, talking))
class Tests(unittest.TestCase):
    def test_a_switch_that_is_already_right_is_left_alone(self):
        self.assertEqual(go({"do": "set", "on": "Dark mode", "to": "on"}), [])
        self.assertEqual(go({"do": "set", "on": "Dark mode", "to": "off"}), [{"a": "click", "id": 1}])
        self.assertEqual(len(go({"do": "set", "on": "Dark mode", "to": "off"}, {"do": "set", "on": "Dark mode", "to": "off"})), 1)
        self.assertEqual(len(go({"do": "press", "on": "Dark mode"}, {"do": "set", "on": "Dark mode", "to": "off"})), 1)
        self.assertEqual([x["a"] for x in go({"do": "press", "on": "Size"}, {"do": "choose", "on": "Size", "option": "Large"})], ["click", "type", "key"])
    def test_a_named_website_is_searched_there(self):
        self.assertIn("reddit.com", go({"do": "search", "on": "Name", "text": "chairs"}, command="Search Reddit for chairs")[0]["u"])
    def test_saving_only_when_asked(self):
        self.assertEqual(go({"do": "press", "on": "Save draft"}, command="Set the name to Eva"), [])
        self.assertEqual(go({"do": "press", "on": "Save draft"}, command="Save it"), [{"a": "click", "id": 2}])
    def test_names(self):
        self.assertEqual(find("bjork joga", V), 3)
        self.assertEqual(find("Inbox", V), 5)
        self.assertEqual(find("Dark mode (checkbox, on)", V), 1)
        for bad in ("Print", "", "Message Tomasz"):
            with self.assertRaises(ValueError): find(bad, V)
    def test_an_unknown_control_stops_the_reply(self):
        self.assertEqual([a["a"] for a in go({"do": "press", "on": "Nope"}, {"do": "press", "on": "Name"})], ["bad"])
        self.assertEqual([a["a"] for a in go({"do": "press", "on": "Inbox"}, {"do": "press", "on": "Nope"})], ["click", "look"])
    def test_old_controls_do_not_count_after_a_new_window(self):
        self.assertEqual([a["a"] for a in go({"do": "open", "app": "Notepad"}, {"do": "fill", "on": "Name", "text": "x"})], ["open", "look"])
    def test_half_a_condition_is_never_acted_on(self):
        self.assertEqual(go({"do": "press", "on": "Inbox"}, command="and if it rains", talking=True), [{"a": "hold"}])
    def test_sending_needs_a_yes(self):
        self.assertIn("risk", go({"do": "message", "on": "Message Maya", "text": "hi", "send": True})[-1])
        self.assertEqual(len(go({"do": "message", "on": "Message Maya", "text": "hi", "send": False})), 1)
    def test_website_search_is_one_address(self):
        self.assertEqual(go({"do": "go", "to": "wikipedia.org"}, {"do": "search", "on": "Name", "text": "black holes"}), [{"a": "url", "u": "https://en.wikipedia.org/w/index.php?search=black+holes"}])
        self.assertEqual(go({"do": "go", "to": "github.com"}), [{"a": "url", "u": "github.com"}])
    def test_history_keeps_no_old_lists_and_no_unread_replies(self):
        b = Nemotron.__new__(Nemotron); b.prompt, b.reading, b.read = "p", None, ""
        b.history = [{"role": "user", "content": "Command: a\nActive window: 'X'\nControls:\n- Secret"}, {"role": "assistant", "content": "ok"}, {"role": "user", "content": "Command: b\nActive window: 'Y'\nControls:\n- Now"}]
        sent = str(b.messages()); self.assertNotIn("Secret", sent); self.assertIn("Now", sent)
    def test_nothing_is_destroyed_unasked(self):
        self.assertEqual(go({"do": "press", "on": "Delete all"}, command="Archive the mail from Maya")[0]["a"], "bad")
        self.assertEqual(go({"do": "press", "on": "Delete all"}, command="Get rid of all this"), [{"a": "click", "id": 7}])
    def test_a_question_changes_nothing(self):
        self.assertEqual([a["a"] for a in go({"do": "press", "on": "Inbox"}, {"do": "say", "text": "3"}, command="How many mails are there?")], ["say"])
    def test_words_nobody_said_are_not_typed_mid_sentence(self):
        self.assertEqual(go({"do": "fill", "on": "Name", "text": "New York"}, command="set the name to", talking=True), [{"a": "done"}])
        self.assertEqual(go({"do": "fill", "on": "Name", "text": "Rome"}, command="set the name to Rome", talking=True)[0]["a"], "type")
    def test_listing(self): self.assertIn("- Name (field, now 'Bob')", listing(V))
if __name__ == "__main__": unittest.main()
