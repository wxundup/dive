"""decide.py without a network: every connection to OpenRouter goes to a small server here that answers, stalls, refuses or hangs up."""
import contextlib, http.client, io, json, os, socket, sys, threading, time, unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import keystore

KEY = "sk-or-v1-invented0000SECRET0000"
held = [KEY]  # what the key store holds; a test empties it
seen, hosts, plan = [], [], []  # requests the server got, hosts the code meant to reach, how to answer the next ones ("ok" after that)


def answers(questions, value=0.9):
    out = {}
    for name, q in questions.items():
        if q["type"] == "choice":
            keys = list(q["criteria"])
            out[name] = {"choice": keys[0], "probabilities": {k: value if k == keys[0] else (1 - value) / max(1, len(keys) - 1) for k in keys}}
        else:
            out[name] = {"noul": value}
    return out


class Server(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"  # so that connections are kept, as OpenRouter keeps them

    def log_message(self, *a):
        pass

    def send(self, code, body, headers={}):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        for k, v in {"Content-Type": "application/json", "Content-Length": str(len(data)), **headers}.items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):  # a warm-up, if the code does one
        self.send(200, {"data": {}})

    do_HEAD = do_GET

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        seen.append({"path": self.path, "body": body, "auth": self.headers.get("Authorization")})
        how = plan.pop(0) if plan else "ok"
        kind, arg = how if isinstance(how, tuple) else (how, None)
        q = body.get("questions", {})
        value = body.get("state", {}).get("n")  # a test can say which number it wants back, to tell answers apart
        try:
            if kind == "ok":
                self.send(200, {"answers": answers(q, 0.9 if value is None else value)})
            elif kind == "slow":
                time.sleep(arg)
                self.send(200, {"answers": answers(q, 0.11)})
            elif kind == "status":
                code, headers = arg
                self.send(code, {"error": {"code": code, "message": f"no, key {self.headers.get('Authorization')}"}}, headers)
            elif kind == "raw":
                self.send(200, arg)
            elif kind == "answers":
                self.send(200, {"answers": arg})
            elif kind == "hang_up":  # reads the request and closes without a word
                self.close_connection = True
            elif kind == "then_close":  # answers as if the connection stays, then closes it
                self.send(200, {"answers": answers(q)})
                self.close_connection = True
        except OSError:
            pass  # the client gave up first


class Local(http.client.HTTPConnection):
    """Stands where HTTPSConnection stood: same calls, no TLS, and always to the server here."""

    def __init__(self, host, port=None, *a, timeout=socket._GLOBAL_DEFAULT_TIMEOUT, context=None, **kw):
        hosts.append(host)
        super().__init__("127.0.0.1", Local.to, timeout=timeout)


_connect = socket.create_connection


def only_here(address, *a, **kw):
    if address[0] not in ("127.0.0.1", "localhost"):
        raise OSError(f"the tests reach no network: {address[0]}")
    return _connect(address, *a, **kw)


def setUpModule():
    global server, decide, patches
    server = ThreadingHTTPServer(("127.0.0.1", 0), Server)
    server.daemon_threads = True
    server.handle_error = lambda *a: None
    threading.Thread(target=server.serve_forever, daemon=True).start()
    patches = [mock.patch.object(http.client, "HTTPSConnection", Local), mock.patch.object(socket, "create_connection", only_here),
               mock.patch.object(keystore, "load", lambda: held[0])]
    for p in patches:
        p.start()
    sys.modules.pop("decide", None)
    import decide


def tearDownModule():
    for p in patches:
        p.stop()
    server.shutdown()
    server.server_close()
    sys.modules.pop("decide", None)


Q = {"dive": {"type": "noul", "instructions": "Is it for the assistant?"},
     "level": {"type": "choice", "instructions": "How hard?", "criteria": {"quick": "a step", "deep": "long work"}}}
STATE = {"newest_words": "open the calculator"}


class Case(unittest.TestCase):
    model = None  # the model every request of the test must name; None means the free one

    def setUp(self):
        Local.to = server.server_address[1]
        seen.clear(), hosts.clear(), plan.clear()
        self.said = io.StringIO()  # whatever the code prints while it works
        for stream in (contextlib.redirect_stdout(self.said), contextlib.redirect_stderr(self.said)):
            stream.__enter__()
            self.addCleanup(stream.__exit__, None, None, None)

    def tearDown(self):
        for r in seen:
            self.assertEqual(r["body"].get("provider", {}).get("data_collection"), "deny", "a request without data_collection: deny")
            self.assertEqual(r["body"]["model"], self.model or decide.FREE)
            self.assertEqual(r["auth"], "Bearer " + KEY)
            self.assertEqual(r["path"], "/api/v1/decisions")
        self.assertLessEqual(set(hosts), {"openrouter.ai"})
        self.assertNotIn(KEY, self.said.getvalue())

    def good(self, got, value=0.9):
        self.assertIsNotNone(got)
        self.assertAlmostEqual(got["dive"], value)
        self.assertEqual(got["level"][0], "quick")
        self.assertAlmostEqual(got["level"][1], value)

    def no_key_in(self, decider):
        for text in (str(decider.problem), repr(decider), self.said.getvalue()):
            self.assertNotIn(KEY, text)
            self.assertNotIn("SECRET", text)

    def short_problem(self, decider):
        self.assertIsInstance(decider.problem, str)
        self.assertTrue(0 < len(decider.problem) <= 160, decider.problem)
        self.no_key_in(decider)


class Asking(Case):
    def test_answers_and_what_is_sent(self):
        d = decide.Decider()
        self.good(d.ask(STATE, Q))
        self.assertEqual(len(seen), 1)
        self.assertEqual(seen[0]["body"]["state"], STATE)
        self.assertEqual(seen[0]["body"]["questions"], Q)
        self.assertIsNone(d.problem)

    def test_free_is_the_default(self):
        self.assertTrue(decide.FREE.endswith(":free"))
        d = decide.Decider()
        for i in range(3):
            d.ask(STATE, Q)
        self.assertEqual({r["body"]["model"] for r in seen}, {decide.FREE})

    def test_a_failure_never_moves_to_the_paid_model(self):
        d = decide.Decider()
        for how in (("status", (429, {})), ("status", (500, {})), ("status", (404, {})), "hang_up", "hang_up", "hang_up"):
            plan[:] = [how] * 3
            d.ask(STATE, Q)
        # tearDown checks that every one of them named the free model

    def test_jev_only_when_chosen(self):
        self.model = decide.JEV
        self.good(decide.Decider(decide.JEV).ask(STATE, Q))

    def test_off_sends_nothing(self):
        d = decide.Decider(None)
        self.assertIsNone(d.ask(STATE, Q))
        self.assertEqual(seen, [])

    def test_no_key(self):
        with mock.patch.object(sys.modules[__name__], "held", [""]):
            d = decide.Decider()
            self.assertIsNone(d.ask(STATE, Q))
        self.assertEqual(seen, [])

    def test_no_network(self):
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            Local.to = s.getsockname()[1]  # nothing listens here
        d = decide.Decider()
        started = time.time()
        self.assertIsNone(d.ask(STATE, Q, wait=1))
        self.assertLess(time.time() - started, 3.5)
        self.no_key_in(d)


class Limits(Case):
    def limited(self, headers):
        d = decide.Decider()
        plan.append(("status", (429, headers)))
        self.assertIsNone(d.ask(STATE, Q))
        self.short_problem(d)
        calls = len(seen)
        for _ in range(3):
            self.assertIsNone(d.ask(STATE, Q))
        self.assertEqual(len(seen), calls, "asked again while limited")
        return d

    def back_after(self, d, seconds):
        time.sleep(seconds)
        self.good(d.ask(STATE, Q))
        self.assertIsNone(d.problem)

    def test_429_with_the_reset_time(self):  # OpenRouter gives it in milliseconds since 1970
        self.back_after(self.limited({"X-RateLimit-Limit": "50", "X-RateLimit-Remaining": "0", "X-RateLimit-Reset": str(int((time.time() + 2) * 1000))}), 3.5)

    def test_429_with_retry_after(self):
        self.back_after(self.limited({"Retry-After": "2"}), 3.5)

    def test_429_without_either(self):
        self.limited({})

    def test_429_with_nonsense_headers(self):
        self.limited({"X-RateLimit-Reset": "soon", "Retry-After": "Wed, 21 Oct 2015 07:28:00 GMT"})

    def test_a_limit_until_tomorrow(self):
        self.limited({"X-RateLimit-Reset": str(int((time.time() + 86400) * 1000))})


class Trouble(Case):
    def test_slow_server(self):
        d = decide.Decider()
        plan.append(("slow", 2))
        started = time.time()
        self.assertIsNone(d.ask(STATE, Q, wait=0.3))
        self.assertLess(time.time() - started, 1.0)
        self.no_key_in(d)
        self.good(d.ask({"n": 0.7}, Q, wait=1.5), 0.7)  # not the late answer to the question before

    def test_the_usual_wait_is_about_a_second(self):
        d = decide.Decider()
        plan[:] = [("slow", 4)] * 3
        started = time.time()
        self.assertIsNone(d.ask(STATE, Q))
        self.assertLess(time.time() - started, 2.0)

    def broken(self, how):
        d = decide.Decider()
        plan.append(how)
        got = d.ask(STATE, Q)
        self.no_key_in(d)
        time.sleep(0.05)
        plan.clear()
        return d, got

    def test_broken_json(self):
        for body in (b"{\"answers\": {\"dive\"", b"<html>bad gateway</html>", b"", b"[1, 2]", b"null", b"{}", b"{\"answers\": null}", b"{\"answers\": []}"):
            with self.subTest(body=body):
                d, got = self.broken(("raw", body))
                self.assertFalse(got)
                self.good(d.ask(STATE, Q))

    def test_an_error_inside_a_200(self):
        d, got = self.broken(("raw", json.dumps({"error": {"code": 502, "message": "provider down " + KEY}}).encode()))
        self.assertFalse(got)
        self.no_key_in(d)

    def test_a_refusal_or_a_missing_answer_is_not_made_up(self):
        for name, sent in (("refusal", {"dive": {"refusal": "I cannot"}, "level": {"refusal": "I cannot"}}), ("missing", {"level": {"choice": "deep", "probabilities": {"deep": 1.0}}}),
                           ("null", {"dive": None, "level": None}), ("wrong types", {"dive": {"noul": "yes"}, "level": {"choice": 3}})):
            with self.subTest(name):
                d, got = self.broken(("answers", sent))
                self.assertNotIn("dive", got or {})
                if name != "missing":
                    self.assertNotIn("level", got or {})

    def test_server_errors(self):
        for code in (401, 402, 403, 404, 500, 502, 503):
            with self.subTest(code=code):
                d = decide.Decider()
                plan[:] = [("status", (code, {}))] * 3
                self.assertIsNone(d.ask(STATE, Q))
                self.no_key_in(d)
                plan.clear()

    def test_a_rejected_key_is_said_without_the_key(self):
        d = decide.Decider()
        plan[:] = [("status", (401, {}))] * 3
        d.ask(STATE, Q)
        self.short_problem(d)

    def test_kept_connection_closed_by_the_other_side(self):
        d = decide.Decider()
        plan.append("then_close")
        self.good(d.ask(STATE, Q))
        time.sleep(0.2)
        self.good(d.ask(STATE, Q))
        self.good(d.ask(STATE, Q))

    def test_hung_up_once_in_the_middle(self):
        d = decide.Decider()
        self.good(d.ask(STATE, Q))
        plan.append("hang_up")
        self.good(d.ask(STATE, Q))

    def test_connections_are_kept(self):
        d = decide.Decider()
        time.sleep(0.2)
        for _ in range(6):
            d.ask(STATE, Q)
        self.assertLess(len(hosts), 6, "a new connection for every question")


class Threads(Case):
    def together(self, d, states):
        got, errors = [None] * len(states), []

        def one(i):
            try:
                got[i] = d.ask(states[i], Q, wait=3)
            except Exception as e:
                errors.append(e)

        threads = [threading.Thread(target=one, args=(i,)) for i in range(len(states))]
        for t in threads:
            t.start()
        for t in threads:
            t.join(8)
        self.assertEqual(errors, [])
        self.assertFalse(any(t.is_alive() for t in threads))
        return got

    def test_two_ask_the_same(self):
        d = decide.Decider()
        plan[:] = [("slow", 0.3)] * 2
        for got in self.together(d, [STATE, STATE]):
            self.good(got, 0.11)

    def test_each_gets_its_own_answer(self):
        d = decide.Decider()
        for _ in range(3):
            values = [i / 20 for i in range(1, 13)]
            for value, got in zip(values, self.together(d, [{"n": v} for v in values])):
                self.good(got, value)


class Questions(Case):
    """The questions the code builds itself: well formed for the API, and read back without trouble."""

    def formed(self, pair):
        state, questions = pair
        json.dumps(state)
        self.assertTrue(state and questions)
        for q in questions.values():
            self.assertIn(q["type"], ("noul", "choice"))
            self.assertTrue(q["instructions"].strip())
            if q["type"] == "choice":
                self.assertTrue(len(q["criteria"]) >= 2)
            elif "criteria" in q:
                self.assertEqual(set(q["criteria"]), {"true", "false"})
        self.assertNotIn("\u2014", json.dumps(pair, ensure_ascii=False))
        d = decide.Decider()
        got = d.ask(*pair)
        self.assertEqual(set(got), set(questions))
        return state, got

    def test_reading(self):
        for known in ({}, dict(told=["open my mail", "scroll down"], running=True, asked="Which one?", window="Inbox", call=True, called="computer", everyday=True, since=3.5, aside=True)):
            with self.subTest(known=known):
                state, got = self.formed(decide.reading("could you pause that", **known))
                self.assertIn("could you pause that", json.dumps(state))
                r = decide.read(got)
                self.assertTrue(0 <= r.dive <= 1 and 0 <= r.finished <= 1 and 0 <= r.quiet <= 1, r)
                self.assertIn(r.took_back, ("none", "last", "all"))
                self.assertIn(r.level, ("quick", "careful", "deep"))

    def test_gate(self):
        state, got = self.formed(decide.gate("see the total", "Click Continue", "Payment - Shop"))
        self.assertIn("Continue", json.dumps(state))
        self.assertTrue(0 <= decide.harm(got) <= 1)

    def test_holds(self):
        state, got = self.formed(decide.holds("the download is done", "Downloads", "0 button 'Cancel'"))
        self.assertIn("download is done", json.dumps([state, decide.holds("the download is done", "Downloads", "0 button 'Cancel'")[1]]))
        self.assertTrue(0 <= decide.true(got) <= 1)

    def test_a_long_screen_is_not_sent_whole(self):
        listing = "\n".join(f"{i} button 'Item {i}' 10,{i}" for i in range(5000))
        state, questions = decide.holds("the download is done", "Downloads", listing)
        self.assertLess(len(json.dumps([state, questions])), 40000)

    def test_part_of_an_answer_does_not_break_reading(self):
        r = decide.read({})  # None, or a reading that takes nothing back
        if r is not None:
            self.assertEqual(r.took_back, "none")
        decide.harm({})
        self.assertLess(decide.true({}), 0.5, "no answer must not count as: the condition is true")


if __name__ == "__main__":
    unittest.main()
