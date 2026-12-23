"""The mouse and the talk key, with a pretend mouse and keyboard."""
import json, os, sys, tempfile, threading, time, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import core as C, hands
C.has_claude = lambda: False
import agent; agent.has_claude = lambda: False


class Mouse(unittest.TestCase):
    def setUp(self):
        self.at, self.button = [500, 500], 0
        self.keep = hands.win32api, hands.u32
        me = self
        hands.win32api = type("W", (), {"GetCursorPos": staticmethod(lambda: tuple(me.at)), "SetCursorPos": staticmethod(lambda p: me.at.__setitem__(slice(None), p))})
        hands.u32 = type("U", (), {"GetAsyncKeyState": staticmethod(lambda k: me.button)})
        self.h = hands.Hands.__new__(hands.Hands); self.h.stop, self.h.held_until = threading.Event(), 0.0; self.h.begin()

    def tearDown(self): hands.win32api, hands.u32 = self.keep

    def move_for(self, secs):
        end = time.time() + secs
        while time.time() < end: self.at[0] += 9; time.sleep(.01)

    def test_a_nudge_only_holds_it_up(self):
        t = threading.Thread(target=self.move_for, args=(.4,)); t.start(); time.sleep(.15); began = time.time(); self.h.check(); self.assertGreater(time.time() - began, .4); self.assertFalse(self.h.stop.is_set())

    def test_going_on_or_clicking_takes_over(self):
        t = threading.Thread(target=self.move_for, args=(2,)); t.start(); time.sleep(.15); self.assertRaises(hands.Stopped, self.h.check); self.h.begin(); t.join()
        self.h.begin(); self.at[0] += 90; self.button = 0x8000; began = time.time(); self.assertRaises(hands.Stopped, self.h.check); self.assertLess(time.time() - began, .1)


class TalkKey(unittest.TestCase):
    def test_a_tap_allows_and_holding_it_is_for_talking(self):
        folder = tempfile.mkdtemp(); json.dump({"model": "haiku", "mode": "key"}, open(folder + "/config.json", "w")); down, held, said = [False], [], []
        c = C.Core(said.append, folder=folder, listen=False); c._down = lambda vk: down[0] and vk != 0x1B; c._ready = lambda: None
        c.ears = type("E", (), dict(other="", expecting=False, listen=lambda s, on: held.append(("mic", on)), hold=lambda s, d: held.append(("key", d))))(); got = []; c.running = True

        def ask():
            t = threading.Thread(target=lambda: got.append(c.confirm("send it"))); t.start(); time.sleep(.3); return t
        t = ask(); down[0] = True; time.sleep(.1); down[0] = False; t.join(1); self.assertEqual(got, [True])
        t = ask(); down[0] = True; time.sleep(.6); self.assertTrue(t.is_alive()); c.on_partial("no", True); self.assertEqual(c.state["heard"], "no"); down[0] = False; time.sleep(.05); self.assertTrue(t.is_alive()); c.on_heard("No", True); t.join(1); self.assertEqual(got, [True, False])
        self.assertEqual([x for x in held if x[0] == "mic"], [("mic", True), ("mic", False)] * 2)
        c.muted = True; t = ask(); self.assertIn("Hold", c.state["hint"]); self.assertNotIn(("mic", True), held[-2:]); c.submit("yeah go ahead"); t.join(1); self.assertEqual(got[-1], True)


unittest.main()
