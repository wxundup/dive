"""Signing in with ChatGPT and talking to the model, against a pretend OpenAI on this PC. Nothing leaves it."""
import base64, hashlib, http.server, json, os, sys, tempfile, threading, time, unittest, urllib.parse, urllib.request
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import jwt
from cryptography.hazmat.primitives.asymmetric import rsa
import agent, chatgpt, signin
KEY, OTHER = (rsa.generate_private_key(public_exponent=65537, key_size=2048) for _ in "ab")
ok = lambda: None
class O:  # the pretend OpenAI: what it saw and how it should behave
    pass
def reset():
    O.seen, O.tokens, O.revoked, O.bodies, O.refresh, O.live, O.claims, O.key, O.scope, O.back, O.reply, O.stale, O.revoke = {}, [], [], [], 0, "", {}, KEY, signin.SCOPES, {}, None, 0, 200
def sse(*events): return "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events).encode()
words = lambda *t: [{"type": "response.output_text.delta", "delta": x} for x in t] + [{"type": "response.completed", "response": {}}]
class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(s, *a): pass
    def out(s, code, body, kind="application/json"):
        body = body if isinstance(body, bytes) else json.dumps(body).encode(); s.send_response(code); s.send_header("Content-Type", kind); s.send_header("Content-Length", str(len(body))); s.end_headers(); s.wfile.write(body)
    def do_GET(s):
        if "jwks" in s.path: k = json.loads(jwt.algorithms.RSAAlgorithm.to_jwk(KEY.public_key())); return s.out(200, {"keys": [{**k, "kid": "1", "use": "sig", "alg": "RS256"}]})
        if s.path == "/v1/models": return s.out(200, {"models": [{"slug": "gpt-x-astra", "display_name": "X Astra", "visibility": "list"}, {"slug": "gpt-x-luna", "display_name": "X Luna", "visibility": "list"}, {"slug": "secret", "visibility": "hide"}]})
        s.out(404, {})
    def do_POST(s):
        raw = s.rfile.read(int(s.headers["Content-Length"]))
        if s.path == "/v1/responses":
            O.bodies.append(json.loads(raw))
            if O.stale: O.stale -= 1; return s.out(401, {"detail": "no"})
            if s.headers["Authorization"] != "Bearer " + O.live: return s.out(401, {"detail": "no"})
            code, body = O.reply or (200, sse(*words('{"a":"key",', '"k":"tab"}\n', '{"a":"done"}')))
            return s.out(code, body, "text/event-stream" if code == 200 else "application/json")
        f = dict(urllib.parse.parse_qsl(raw.decode())); O.tokens.append(f)
        if s.path.endswith("/revoke"): O.revoked.append(f); return s.out(O.revoke, {})
        if f["grant_type"] == "refresh_token":
            if f["refresh_token"] != f"r{O.refresh}": return s.out(400, {"error": "refresh_token_reused"})
            O.refresh += 1
        else:
            good = base64.urlsafe_b64encode(hashlib.sha256(f["code_verifier"].encode()).digest()).rstrip(b"=").decode() == O.seen["code_challenge"] and f["redirect_uri"] == O.seen["redirect_uri"]
            if not good or f["client_id"] != "oaiapp_1": return s.out(400, {"error": "invalid_grant"})
        O.live = f"access-{O.refresh}"; now = int(time.time())
        idt = jwt.encode({"iss": signin.AUTH, "aud": "oaiapp_1", "sub": "u1", "email": "me@example.com", "iat": now, "exp": now + 600, "nonce": O.seen["nonce"], **O.claims}, O.key, "RS256", headers={"kid": "1"})
        s.out(200, {"access_token": O.live, "refresh_token": f"r{O.refresh}", "id_token": idt, "expires_in": 3600, "scope": O.scope})
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H); server.handle_error = lambda *a: None  # clients hang up on purpose
threading.Thread(target=server.serve_forever, daemon=True).start()
signin.AUTH = f"http://127.0.0.1:{server.server_port}"; signin.API = signin.AUTH + "/v1"
def person(url):
    """What the browser does: allow it and come back to Dive."""
    O.seen = dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(url).query))
    def go():
        try: urllib.request.urlopen(O.seen["redirect_uri"] + "?" + urllib.parse.urlencode({k: v for k, v in {"code": "c", "state": O.seen["state"], "client_id": "oaiapp_1", **O.back}.items() if v}), timeout=5).read()
        except OSError: pass
    threading.Thread(target=go, daemon=True).start(); return True
class Tests(unittest.TestCase):
    def setUp(s): reset(); s.dir = tempfile.mkdtemp(); s.a = signin.Account(s.dir)
    def signed(s): s.assertTrue(s.a.sign_in(person)); return s.a
    def test_first_sign_in(s):
        a = s.signed(); q = O.seen
        s.assertEqual((q["client_id"], q["agent_name_hint"], q["resource"], q["code_challenge_method"]), ("dynamic_agent_client", "Dive", signin.API, "S256")); s.assertTrue(q["ext_agent_host_id"].startswith("urn:uuid:")); s.assertIn(signin.PLAN, q["scope"])
        s.assertEqual((a.on, a.email, a.token(), a.busy), (True, "me@example.com", "access-0", False)); s.assertEqual(a.models(), [["gpt-x-astra", "X Astra"], ["gpt-x-luna", "X Luna"]]); s.assertEqual(chatgpt.choose(a.models()), "gpt-x-luna")
        raw = open(a.path, "rb").read(); s.assertNotIn(b"access-0", raw); s.assertNotIn(b"me@example", raw); s.assertEqual(signin.Account(s.dir).token(), "access-0")
    def test_answers_that_must_not_count(s):
        for change, says in (({"claims": {"nonce": "x"}}, "nonce"), ({"claims": {"aud": "other"}}, "Audience"), ({"claims": {"iss": "https://evil"}}, "Issuer"), ({"claims": {"exp": 1}}, "Expired"), ({"key": OTHER}, "Signature"), ({"scope": "openid email"}, "not allowed"),
                             ({"back": {"error": "access_denied"}}, "not allowed"), ({"back": {"iss": "https://evil"}}, "did not come"), ({"back": {"client_id": ""}}, "incomplete"), ({"back": {"code": ""}}, "incomplete")):
            reset(); [setattr(O, k, v) for k, v in change.items()]
            with s.subTest(change), s.assertRaisesRegex(signin.SignInError, says): s.a.sign_in(person)
            s.assertFalse(s.a.on)
    def test_a_stranger_cannot_answer_and_cancel_works(s):
        O.back = {"state": "guess"}; threading.Timer(.8, s.a.cancel).start(); s.assertFalse(s.a.sign_in(person)); s.assertFalse(s.a.on); s.assertEqual(O.tokens, [])
    def test_coming_back_uses_the_same_registration(s):
        a = s.signed(); host = O.seen["ext_agent_host_id"]; s.assertTrue(a.sign_out()); s.assertEqual((O.revoked[0]["token"], a.on), ("r0", False)); s.assertNotIn("access_token", a.data)
        O.back = {"client_id": ""}; s.signed(); s.assertEqual((O.seen["client_id"], O.seen["ext_agent_host_id"]), ("oaiapp_1", host)); s.assertNotIn("agent_name_hint", O.seen)
        O.claims = {"sub": "u2"}
        with s.assertRaisesRegex(signin.SignInError, "different"): a.sign_in(person)
    def test_sign_out_without_an_answer_is_said(s):
        a = s.signed(); O.revoke = 400; s.assertFalse(a.sign_out()); s.assertFalse(a.on)
    def test_one_refresh_for_many(s):
        a = s.signed(); a.data["expires"] = 0; got = []; ts = [threading.Thread(target=lambda: got.append(a.token())) for _ in range(8)]; [t.start() for t in ts]; [t.join() for t in ts]
        s.assertEqual((set(got), O.refresh), ({"access-1"}, 1)); s.assertEqual(signin.Account(s.dir).data["refresh_token"], "r1")
    def test_signed_out_elsewhere(s):
        a = s.signed(); a.data["expires"] = 0; O.refresh = 5
        with s.assertRaisesRegex(signin.SignInError, "Sign in again"): a.token()
        s.assertFalse(a.on)
    # --- the model
    def test_a_reply_and_what_is_sent(s):
        b = chatgpt.ChatGPT(s.signed(), "SYS", "gpt-x-luna"); s.assertEqual([x["a"] for x in agent.lines_to_actions(b.ask("one\nActive window: A", "AAA", ok))], ["key", "done"]); "".join(b.ask("two\nActive window: B", None, ok)); "".join(b.ask("three\nActive window: C", ["B1", "B2"], ok)); d = O.bodies[-1]
        s.assertEqual(set(d), {"model", "instructions", "input", "reasoning", "store", "stream"}); s.assertEqual((d["store"], d["stream"], d["instructions"]), (False, True, "SYS")); s.assertEqual([m["role"] for m in d["input"]], ["user", "assistant"] * 2 + ["user"])
        s.assertEqual(d["input"][0]["content"], [{"type": "input_text", "text": "one"}]); s.assertEqual([c["type"] for c in d["input"][-1]["content"]], ["input_image", "input_image", "input_text"])
    def test_an_old_token_is_renewed_once(s):
        b = chatgpt.ChatGPT(s.signed(), "S", "m"); O.stale = 1; s.assertIn("tab", "".join(b.ask("x", None, ok))); s.assertEqual((O.refresh, len(O.bodies)), (1, 2)); O.stale = 5
        with s.assertRaisesRegex(RuntimeError, "Sign in again"): "".join(b.ask("x", None, ok))
        s.assertEqual(len(O.bodies), 4)
    def test_limits_and_broken_answers(s):
        b = chatgpt.ChatGPT(s.signed(), "S", "m"); full = {"code": "subscription_sharing_usage_limit_exceeded"}
        for reply, says in (((429, json.dumps({"error": full}).encode()), "limit"), ((200, sse({"type": "response.failed", "response": {"error": full}})), "limit"), ((403, b'{"error":{"code":"subscription_sharing_user_not_eligible"}}'), "cannot be used"), ((400, b'{"error":{"code":"subscription_sharing_unsupported_capability","param":"model"}}'), "model"),
                            ((503, b"<html>"), "unavailable"), ((200, sse(*words("abc")[:-1])), "broke off"), ((200, sse({"type": "response.completed"})), "empty")):
            O.reply = reply
            with s.subTest(says), s.assertRaisesRegex(RuntimeError, says) as e: "".join(b.ask("x", None, ok))
            s.assertNotIsInstance(e.exception, agent.nemotron.Down)
    # --- without Claude
    def test_dive_without_claude(s):
        was = agent.has_claude; agent.has_claude = lambda: False
        try:
            a = agent.Agent(folder=s.dir, account=s.a); s.assertIsNone(a.spare)
            with s.assertRaisesRegex(RuntimeError, "not installed"): a._conversation()
            a.model = "glm"
            with s.assertRaisesRegex(RuntimeError, "stronger"): a._conversation()
            s.signed(); s.assertEqual(a._conversation()[0].kind, "chatgpt"); a.model = "chatgpt"; b, fresh = a._conversation(); s.assertFalse(fresh); a.gpt = "gpt-x-astra"; c, fresh = a._conversation(); s.assertEqual((fresh, c.model), (True, "gpt-x-astra")); a.close()
        finally: agent.has_claude = was
if __name__ == "__main__": unittest.main()
