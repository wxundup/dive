"""Sign in with ChatGPT, so requests use the person's own ChatGPT plan.

This is OpenAI's flow for open source apps: https://developers.openai.com/siwc/token-sharing-open-source/sign-in
Every person registers their own client while signing in, so there is no client secret and nothing to configure.
The tokens are encrypted by Windows for this user and kept outside the project folder. Dive never logs them.
"""
import base64, hashlib, http.server, json, os, secrets, threading, time, urllib.error, urllib.parse, urllib.request, uuid, webbrowser

import jwt, win32crypt

AUTH, API = "https://auth.openai.com", "https://api.openai.com/v1"
NAME = "Dive"
NEW_CLIENT = "dynamic_agent_client"
PLAN = "chatgpt.tokens.use.direct"  # the permission to use the ChatGPT plan
SCOPES = f"openid profile email offline_access resource.invoke {PLAN}"
USAGE = "https://chatgpt.com/settings/usage"
WAIT = 300  # seconds to finish in the browser
GONE = {"invalid_grant", "invalid_refresh_token", "token_expired", "refresh_token_expired", "refresh_token_invalidated", "refresh_token_reused"}
PAGE = "<!doctype html><meta charset=utf-8><title>Dive</title><body style='font:600 20px/1.5 system-ui;margin:18vh auto;max-width:26em;padding:0 1em;color:#04263d'>{}</body>"


class SignInError(RuntimeError):
    pass


def _post(url, fields):
    """(status, answer). The answer is {} when it is not JSON."""
    try:
        with urllib.request.urlopen(urllib.request.Request(url, urllib.parse.urlencode(fields).encode()), timeout=20) as r:
            status, raw = r.status, r.read()
    except urllib.error.HTTPError as e:
        status, raw = e.code, e.read()
    except OSError as e:
        raise SignInError("OpenAI could not be reached") from e
    try:
        answer = json.loads(raw or b"{}")
    except ValueError:
        answer = {}
    return status, answer if isinstance(answer, dict) else {}


def _code(answer):
    e = answer.get("error")
    return str((e.get("code") if isinstance(e, dict) else e) or "")


def who(id_token, client_id, nonce):
    """The checked contents of an ID token: signature, issuer, audience, expiry and nonce."""
    try:
        key = jwt.PyJWKClient(AUTH + "/.well-known/jwks.json", timeout=20).get_signing_key_from_jwt(id_token)
        claims = jwt.decode(id_token, key, algorithms=["RS256"], audience=client_id, issuer=AUTH, leeway=60, options={"require": ["exp", "iat", "iss", "aud", "sub", "nonce"]})
    except jwt.PyJWTError as e:
        raise SignInError(f"The sign-in could not be verified ({type(e).__name__})") from None
    if not secrets.compare_digest(str(claims["nonce"]), nonce):
        raise SignInError("The sign-in could not be verified (nonce)")
    return claims


class Account:
    def __init__(self, folder=None):
        self.path = os.path.join(folder or os.path.join(os.environ["LOCALAPPDATA"], "Dive"), "chatgpt.bin")
        self.lock, self.attempt = threading.Lock(), None
        try:
            with open(self.path, "rb") as f:
                self.data = json.loads(win32crypt.CryptUnprotectData(f.read(), None, None, None, 0)[1])
        except Exception:  # none yet, or made by another Windows user
            self.data = {}

    def _save(self):
        os.makedirs(os.path.dirname(self.path), exist_ok=True)
        with open(self.path + ".new", "wb") as f:
            f.write(win32crypt.CryptProtectData(json.dumps(self.data).encode(), None, None, None, None, 0))
        os.replace(self.path + ".new", self.path)

    @property
    def on(self):
        return bool(self.data.get("refresh_token"))

    @property
    def email(self):
        return self.data.get("email", "") if self.on else ""

    @property
    def busy(self):
        return self.attempt is not None

    # --- signing in ----------------------------------------------------------
    def cancel(self):
        if self.attempt:
            self.attempt.set()

    def sign_in(self, browse=webbrowser.open):
        """Opens the browser and waits for the person to come back. Returns False when they cancelled."""
        if self.busy:
            return False
        stop = self.attempt = threading.Event()
        try:
            return self._sign_in(browse, stop)
        finally:
            self.attempt = None

    def _sign_in(self, browse, stop):
        if not self.data.get("host"):
            self.data["host"] = f"urn:uuid:{uuid.uuid4()}"  # names this installation, says nothing about the person
            self._save()
        known = self.data.get("client_id")
        state, nonce, verifier, back = secrets.token_urlsafe(32), secrets.token_urlsafe(32), secrets.token_urlsafe(64), {}

        class Callback(http.server.BaseHTTPRequestHandler):
            timeout = 10

            def do_GET(self):
                url = urllib.parse.urlsplit(self.path)
                q = {k: v[0] for k, v in urllib.parse.parse_qs(url.query).items()}
                mine = url.path == "/auth/callback" and secrets.compare_digest(q.get("state", "").encode(), state.encode())
                body = PAGE.format("You can close this tab and go back to Dive." if mine else "This page is not part of a sign-in.").encode()
                self.send_response(200 if mine else 404)
                for k, v in (("Content-Type", "text/html; charset=utf-8"), ("Content-Length", str(len(body))), ("Cache-Control", "no-store"), ("Referrer-Policy", "no-referrer")):
                    self.send_header(k, v)
                self.end_headers()
                self.wfile.write(body)
                if mine and not back:
                    back.update(q)

            def log_message(self, *a):  # the address holds the code
                pass

        server = http.server.HTTPServer(("127.0.0.1", 0), Callback)
        server.timeout = 0.2
        try:
            redirect = f"http://127.0.0.1:{server.server_port}/auth/callback"
            ask = {"client_id": known or NEW_CLIENT, "ext_agent_host_id": self.data["host"], "response_type": "code", "redirect_uri": redirect, "scope": SCOPES, "resource": API, "state": state,
                   "nonce": nonce, "code_challenge_method": "S256", "code_challenge": base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()}
            if not known:
                ask["agent_name_hint"] = NAME
            else:
                ask.update({k: v for k, v in (("id_token_hint", self.data.get("id_token")), ("login_hint", self.data.get("email"))) if v})
            if not browse(f"{AUTH}/api/accounts/authorize?{urllib.parse.urlencode(ask)}"):
                raise SignInError("The browser could not be opened")
            end = time.time() + WAIT
            while not back:
                if stop.is_set():
                    return False
                if time.time() > end:
                    raise SignInError("Nobody finished the sign-in in the browser")
                server.handle_request()
        finally:
            server.server_close()
        if back.get("iss", AUTH) != AUTH:
            raise SignInError("The answer did not come from OpenAI")
        if back.get("error"):
            raise SignInError("ChatGPT access was not allowed" if back["error"] == "access_denied" else f"OpenAI refused the sign-in ({back['error'][:60]})")
        client = back.get("client_id") or known
        if not back.get("code") or not client or client == NEW_CLIENT or (known and client != known):
            raise SignInError("OpenAI's answer was incomplete. Try again")
        status, t = _post(AUTH + "/api/accounts/oauth/token", {"grant_type": "authorization_code", "client_id": client, "code": back["code"], "code_verifier": verifier, "redirect_uri": redirect, "resource": API})
        if status != 200 or not t.get("id_token") or not t.get("access_token"):
            raise SignInError(f"OpenAI refused the sign-in ({_code(t)[:60] or status})")
        claims = who(t["id_token"], client, nonce)
        if known and self.data.get("subject") and claims["sub"] != self.data["subject"]:
            raise SignInError("That is a different ChatGPT account than before")
        if PLAN not in t.get("scope", "").split():
            raise SignInError("Dive was not allowed to use the ChatGPT plan. Sign in again and allow it")
        if not t.get("refresh_token"):
            raise SignInError("OpenAI's answer was incomplete. Try again")
        with self.lock:
            self.data.update(client_id=client, subject=claims["sub"], email=claims.get("email", ""), id_token=t["id_token"])
            self._keep(t)
        return True

    def _keep(self, t):
        self.data.update(access_token=t["access_token"], refresh_token=t.get("refresh_token") or self.data.get("refresh_token"), expires=time.time() + float(t.get("expires_in") or 3600))
        self._save()

    # --- using it --------------------------------------------------------------
    def token(self, refused=None):
        """A working access token. `refused` is one the API just turned down."""
        with self.lock:  # a refresh token works once, so only one refresh at a time
            if not self.on:
                raise SignInError("Sign in to ChatGPT in Settings first")
            if self.data["access_token"] != refused and time.time() < self.data["expires"] - 120:
                return self.data["access_token"]
            status, t = _post(AUTH + "/api/accounts/oauth/token", {"grant_type": "refresh_token", "client_id": self.data["client_id"], "refresh_token": self.data["refresh_token"], "resource": API})
            if status == 200 and t.get("access_token"):
                self._keep(t)
                return self.data["access_token"]
            if _code(t) in GONE:
                self._clear()
                raise SignInError("ChatGPT signed Dive out. Sign in again in Settings")
            raise SignInError(f"ChatGPT access could not be renewed ({_code(t)[:60] or status}). Try again")

    def models(self):
        """[[id, name], ...] as this account may use them."""
        try:
            with urllib.request.urlopen(urllib.request.Request(API + "/models", headers={"Authorization": "Bearer " + self.token()}), timeout=15) as r:
                return [[m["slug"], m.get("display_name") or m["slug"]] for m in json.load(r).get("models", []) if m.get("visibility") == "list"]
        except (OSError, ValueError, KeyError, SignInError):
            return []

    def _clear(self):
        """The registration and the host stay, for the next sign-in."""
        self.data = {k: v for k, v in self.data.items() if k in ("host", "client_id", "subject")}
        self._save()

    def sign_out(self):
        """Ends the session at OpenAI and here. Returns whether OpenAI confirmed it."""
        with self.lock:
            token, ended = self.data.get("refresh_token"), False
            for wait in (0, 1, 2) if token else ():
                time.sleep(wait)
                try:
                    status = _post(AUTH + "/api/accounts/oauth/revoke", {"token": token, "token_type_hint": "refresh_token", "client_id": self.data["client_id"]})[0]
                except SignInError:
                    continue
                ended = status == 200
                if status < 500:
                    break
            self._clear()
            return ended or not token
