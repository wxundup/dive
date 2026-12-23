"""An OpenAI model on the person's own ChatGPT plan, through the public Responses API. Sees screenshots and speaks the same actions as Haiku."""
import http.client, json, queue, threading, time, urllib.parse

import signin
from nemotron import Nemotron

FAST = ("luna", "terra")  # the quick families, best first. Voice control needs speed more than depth
LIMIT = "The ChatGPT plan limit for Dive is reached. See Manage usage in Settings"


def choose(models, wanted=None):
    ids = [m[0] for m in models]
    return wanted if wanted in ids else next((i for f in FAST for i in ids if f in i), ids[0] if ids else wanted or "gpt-6-luna")


class ChatGPT(Nemotron):
    kind, broad, fault, needs_end = "chatgpt", False, RuntimeError, True

    def __init__(self, account, system, model):
        self.account, self.model = account, model
        super().__init__(system, first_word=20, whole=40)
        self.error = None if account.on else "Sign in to ChatGPT in Settings first"

    @classmethod
    def room(cls, keep=0):
        return True

    # --- how to talk to this API ----------------------------------------------
    def _connect(self):
        url = urllib.parse.urlsplit(signin.API)
        return (http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection)(url.netloc, timeout=self.first_word + 1)

    def _path(self):
        return urllib.parse.urlsplit(signin.API).path + "/responses"

    def _headers(self, refused=None):
        self.sent_with = self.account.token(refused)
        return {"Authorization": "Bearer " + self.sent_with, "Content-Type": "application/json", "Accept": "text/event-stream"}

    def _renewed(self):
        return self._headers(self.sent_with)

    def _refused(self, status, raw):
        try:
            answer = json.loads(raw)
        except ValueError:
            answer = {}
        return self._problem(answer.get("error") if isinstance(answer, dict) else None, status)

    def _problem(self, e, status=0):
        e = e if isinstance(e, dict) else {}
        code = str(e.get("code") or "")
        if code == "subscription_sharing_usage_limit_exceeded" or (status == 429 and not code):
            return RuntimeError(LIMIT)
        if code == "subscription_sharing_user_not_eligible":
            return RuntimeError("This ChatGPT account cannot be used in other apps. Pick another model in Settings")
        if code == "subscription_sharing_unsupported_capability" or code == "model_not_found":
            return RuntimeError(f"ChatGPT does not accept this here: {str(e.get('param') or self.model)[:60]}. Try another ChatGPT model in Settings")
        if status in (401, 403):
            return RuntimeError("ChatGPT did not accept Dive's sign-in. Sign in again in Settings")
        return RuntimeError(f"ChatGPT is unavailable right now ({code[:60] or status or 'no reason given'})")

    tools = None  # {"type": "web_search"} for research, see research.py
    saw = staticmethod(lambda kind, value: None)

    def _words(self, d, over):
        kind = d.get("type")
        if kind == "response.output_item.done" and (d.get("item") or {}).get("type") == "web_search_call":
            did = d["item"].get("action") or {}
            if did.get("type") == "search":
                self.saw("search", did.get("query") or next(iter(did.get("queries") or []), ""))
                for s in did.get("sources") or []:
                    self.saw("found", s.get("url"))
            elif did.get("url"):
                self.saw("open", did["url"])
                self.saw("read", did["url"])
        elif kind == "response.output_text.annotation.added":
            self.saw("found", (d.get("annotation") or {}).get("url"))
        if kind == "response.output_text.delta":
            return d.get("delta")
        if kind == "response.completed":
            over.ended = True
        elif kind == "response.failed":
            raise self._problem((d.get("response") or {}).get("error"))
        elif kind == "error":
            raise self._problem(d.get("error") or d)
        elif kind == "response.incomplete":
            raise RuntimeError("ChatGPT stopped in the middle of its answer")

    # --- the conversation --------------------------------------------------------
    def messages(self):
        """Only the last two pictures and lists count. Older ones are stale and slow it down."""
        out, fresh = [], 2
        for m in reversed(self.history):
            if m["role"] == "assistant":
                out.append({"role": "assistant", "content": [{"type": "output_text", "text": m["content"]}]})
                continue
            text, pictures = (m["content"], m.get("picture") or []) if fresh else (m["content"].split("\nActive window:")[0], [])
            fresh = max(0, fresh - 1)
            out.append({"role": "user", "content": [{"type": "input_image", "image_url": "data:image/jpeg;base64," + p, "detail": "high"} for p in ([pictures] if isinstance(pictures, str) else pictures)] + [{"type": "input_text", "text": text}]})
        return out[::-1]

    def ask(self, text, picture, check):
        if self.error:
            raise RuntimeError(self.error)
        self.cancel()
        self.turns, self.used, self.read = self.turns + 1, time.time(), ""
        self.history.append({"role": "user", "content": text, "picture": picture})
        body = {"model": self.model, "instructions": self.prompt, "input": self.messages(), "reasoning": {"effort": "low"}, "store": False, "stream": True}
        if self.tools:
            body.update(tools=self.tools, include=["web_search_call.action.sources"])
        q, self.reading = queue.Queue(), threading.Event()
        threading.Thread(target=self._fetch, args=(json.dumps(body), q, self.reading), daemon=True).start()
        return self._reply(q, check, self.first_word)
