"""NVIDIA Nemotron 3 Nano Omni through OpenRouter's free endpoint. Same interface as Haiku in agent.py.

It is a small model, so it gets its own prompt and a short, clean history. No screenshots are sent: NVIDIA may keep what it receives.
"""
import difflib, http.client, json, os, queue, re, threading, time, unicodedata
from urllib.parse import quote_plus

import keystore

MODEL = "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free"
HOST, PATH = "openrouter.ai", "/api/v1/chat/completions"
FIRST_WORD, THINKING, WHOLE = 2, 4, 10  # seconds before Haiku takes over; the second is for hard commands
PER_MINUTE = 20  # OpenRouter's limit for free models
RECENT = 8  # earlier messages that are sent along

with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "prompt_nemotron.txt"), encoding="utf-8") as f:
    PROMPT = f.read()

ROLES = {"edit": "field", "combobox": "dropdown", "item": "item", "listitem": "item", "tabitem": "tab"}
SITES = {"youtube": "https://www.youtube.com/results?search_query=", "wikipedia": "https://en.wikipedia.org/w/index.php?search=",
         "google": "https://www.google.com/search?q=", "amazon": "https://www.amazon.com/s?k=", "github": "https://github.com/search?q=",
         "reddit": "https://www.reddit.com/search/?q=", "maps": "https://www.google.com/maps/search/", "spotify": "https://open.spotify.com/search/"}


def listing(view):
    """The controls by name, without numbers or places. A small model mixes those up."""
    out = []
    for e in view.elements:
        state = (e[6] if len(e) > 6 else "").replace("value=", "now ")
        if e[1]:
            out.append(f"- {e[1]} ({ROLES.get(e[0], e[0])}{', ' + state if state else ''})")
    return "\n".join(dict.fromkeys(out))


class Missing(ValueError):
    pass


def plain(text):
    text = unicodedata.normalize("NFKD", str(text)).encode("ascii", "ignore").decode()
    return " ".join(re.sub(r"[\W_]+", " ", text).lower().split())


def find(name, view, roles=()):
    """The number of the control the model means. Raises ValueError when that is not certain enough to act on."""
    name = plain(re.sub(r" \((?:[^()]*)\)$", "", str(name)))
    named = [(i, plain(e[1])) for i, e in enumerate(view.elements) if e[1]]
    for some in ([(i, n) for i, n in named if view.elements[i][0] in roles], [(i, n) for i, n in named if view.elements[i][0] != "text"], named):
        same = [i for i, n in some if n == name]
        if same:
            return same[0]
    near = [(i, n) for i, n in named if name and f" {name} " in f" {n} "]
    if len({n for _, n in near}) == 1:
        return near[0][0]
    close = sorted(((difflib.SequenceMatcher(None, name, n).ratio(), i) for i, n in named), reverse=True)
    if close and close[0][0] > .8 and (len(close) == 1 or close[0][0] - close[1][0] > .1):
        return close[0][1]
    raise Missing(f"there is no control called {name!r} in the list")


SAVES = re.compile(r"^(?:save|apply|submit|publish|post|finish|ok|okay)\b", re.I)
ASKED = re.compile(r"\b(?:sav|appl|submit|publish|post|finish|ok|okay|store|keep|confirm|done|upload|draft)", re.I)
UNSURE = re.compile(r"(?:and |but |so |well |oh )*(?:if|when|whenever|unless|once|maybe|suppose)\b", re.I)


DESTROYS = re.compile(r"\b(?:delete|remove|erase|discard|empty|uninstall|format|clear|wipe)\b", re.I)
DESTROY_ASKED = re.compile(r"delet|remov|eras|discard|empty|uninstall|format|clear|wip(?:e|ing)|get rid|trash|\bbin\b|throw|\brid\b", re.I)
QUESTION = re.compile(r"(?:(?:hey|ok|okay|so|and)[, ]+)*(?:what|what's|whats|who|who's|how many|how much|is|are|does|did|do i|am i|which|where|when|why)\b", re.I)
WRITES = re.compile(r"\b(?:write|compose|poem|draft|reply|answer|story|note|list)\b", re.I)
HARD = re.compile(r"\b(?:actually|no wait|wait|never ?mind|forget|instead|rather|don't|do not|not|without|except|but|only|all|every|everything|both|each|then|and|"
                  r"after|before|if|unless|until|to|from|rename|make|archive|move|get rid)\b|,", re.I)


TAKEN_BACK = re.compile(r"\b(?:never ?mind|forget (?:it|that|about)|scratch that|cancel that|leave (?:it|that))\b", re.I)
SEES = re.compile(r"\b(?:looking at|look like|looks like|see|picture|image|photo|video|icon|colou?r|draw|drag|drop|script|rename .*files|repeat|times|each|batch|command (?:called|named|for|that)|chart|graph|map|game|screenshot|"
                  r"(?:top|bottom) (?:left|right)|on the (?:left|right)|other (?:screen|monitor))\b", re.I)


def beyond(command):
    """Needs eyes, or untangling, that this model does not have. Straight to Haiku."""
    return bool(TAKEN_BACK.search(command) or SEES.search(command))


def hard(command, talking=False):
    """More than one plain step, or words that are easy to misread. Worth a moment of thought."""
    return talking or bool(HARD.search(command) or QUESTION.match(command)) or len(command.split()) > 8


def steps(actions, view, command="", talking=False):
    """Turns the model's few broad steps into Dive's own actions. Details and safety are decided here, not by the model."""
    if talking and UNSURE.match(command):  # half a condition is never something to act on
        yield {"a": "hold"}
        return
    actions = _joined(actions)
    last, flipped = None, set()
    pressed = False  # a press can bring up new controls
    moved = False  # another window or page is coming up, so the list of controls no longer counts
    for s in actions:
        try:
            if s.get("on") is not None and moved:
                yield {"a": "look"}
                return
            if s.get("do") == "window":
                title = plain(s["title"])
                if title and title in plain(view.title):  # it is already in front
                    continue
                tabs = [e[1] for e in view.elements if e[0] in ("tab", "tabitem") and title and title in plain(e[1])]
                if tabs:
                    s = {"do": "press", "on": tabs[0]}
            named = re.search(r"\b(" + "|".join(SITES) + r")\b", command, re.I)
            if s.get("do") == "search" and named and named[1].lower() not in plain(view.title):
                s = {"do": "web", "site": named[1], "text": s["text"]}  # they named a website, not this window's own search
            if s.get("do") == "fill" and last is not None and find(s["on"], view) == last and view.elements[last][0] not in ("edit", "document", "combobox"):
                s = {"do": "type", "text": s["text"]}  # it opened a box to type in, such as the name of a new folder
            for a in _step(s, view):
                name = view.elements[a["id"]][1] if a.get("id") is not None else ""
                if a["a"] == "click" and view.elements[a["id"]][0] in ("checkbox", "switch", "radio", "combobox"):
                    if a["id"] in flipped:  # twice is the same as not at all
                        continue
                    flipped.add(a["id"])
                if QUESTION.match(command) and a["a"] not in ("say", "look", "done", "hold"):  # a question changes nothing
                    continue
                extra = unasked(name, view.elements[a["id"]][0], command) if a["a"] == "click" else None
                if extra == "destroy":
                    raise ValueError(f"{name!r} destroys something and the user did not ask for that")
                if talking and a["a"] == "type" and a["text"] and not WRITES.search(command) and not set(plain(a["text"]).split()) & set(plain(command).split()):
                    yield {"a": "done"}  # it made up words the user has not said yet
                    return
                if extra == "save":
                    continue  # nobody asked for that
                yield a
                moved = moved or a["a"] in ("open", "url", "focus")
                pressed = pressed or a["a"] == "click"
                last = a.get("id") if a["a"] == "click" else None
        except Missing as e:
            yield {"a": "look"} if pressed else {"a": "bad", "why": str(e)}
            return
        except (ValueError, KeyError, TypeError, AttributeError) as e:
            yield {"a": "bad", "why": str(e) if isinstance(e, ValueError) else f"the step {json.dumps(s)[:80]} is incomplete"}
            return


def unasked(name, role, command):
    """Why a press on this control goes beyond the command: "save", "destroy", or None."""
    if SAVES.match(name) and not ASKED.search(command) and plain(name) not in plain(command):
        return "save"
    if role == "button" and command and DESTROYS.search(name) and not DESTROY_ASKED.search(command):
        return "destroy"


def _joined(actions):
    """"Go to wikipedia.org" and then "search" is one step: the search page has an address of its own."""
    held = None
    for s in actions:
        if held and s.get("do") == "search":
            s, held = {"do": "web", "site": held["to"], "text": s.get("text", "")}, None
        elif held:
            yield held
            held = None
        if s.get("do") == "go" and site(s.get("to")) in SITES:
            held = s
        else:
            yield s
    if held:
        yield held


def site(name):
    return re.sub(r"^(https?://)?(www\.)?|\.(com|org)/?$", "", str(name).lower().strip())


def _step(s, view):
    do = {"click": "press", "switch": "set", "select": "press"}.get(s.get("do"), s.get("do"))
    text = str(s.get("text", ""))
    if do in ("done", "look", "hold"):
        return [{"a": do}]
    if do == "say":
        return [{"a": "say", "text": text}]
    if do == "press":
        i = find(s["on"], view)
        return [{"a": "click", "id": i, **({"count": 2} if s.get("double") else {}), **({"button": "right"} if s.get("right") else {})}]
    if do in ("fill", "search", "message"):
        i = find(s["on"], view, ("edit", "document", "combobox"))
        if view.elements[i][0] in ("button", "checkbox", "link", "tab", "tabitem"):
            raise ValueError(f"{s['on']!r} is not a field")
        out = [{"a": "type", "id": i, "text": text, "clear": True}]
        if do == "search":
            out.append({"a": "key", "k": "enter"})
        if do == "message" and s.get("send") is not False:
            out.append({"a": "key", "k": "enter", "risk": f"Send “{text[:80]}”"})
        return out
    if do == "set":
        i = find(s["on"], view, ("checkbox", "switch", "radio"))
        state, want = (view.elements[i][6] if len(view.elements[i]) > 6 else ""), str(s["to"]).lower() in ("on", "true")
        return [] if state in ("on", "off") and (state == "on") == want else [{"a": "click", "id": i}]
    if do == "choose":
        i = find(s["on"], view, ("combobox",))
        return [{"a": "click", "id": i}, {"a": "type", "text": str(s["option"])}, {"a": "key", "k": "enter"}]
    if do == "web":
        name = str(s["site"]).lower().strip()
        base = SITES.get(site(name)) or SITES["google"] + quote_plus(f"site:{name} " if "." in name else f"{name} ")
        return [{"a": "url", "u": base + quote_plus(text)}]
    if do == "go":
        return [{"a": "url", "u": str(s["to"])}]
    if do == "open":
        return [{"a": "open", "app": str(s["app"])}]
    if do == "window":
        return [{"a": "focus", "title": str(s["title"])}]
    if do == "move":
        return [{"a": "move", "title": str(s["title"]), "screen": int(s["screen"])}]
    if do == "type":
        return [{"a": "type", "text": text}]
    if do == "key":
        return [{"a": "key", "k": str(s["keys"]).lower()}]
    if do == "scroll":
        return [{"a": "scroll", "dy": 7 if s.get("to") == "up" else -7}]
    raise ValueError(f"there is no step called {do!r}")


class Down(RuntimeError):
    """The model gave no usable answer. Haiku can take over."""


class Nemotron:
    kind, fault, needs_end, model = "small", Down, False, "nemotron"
    broad = True  # speaks in a few broad steps, see steps(), and gets no pictures
    sent = []  # when each request of the last minute went out, for all conversations

    def __init__(self, prompt=None, first_word=None, whole=WHOLE, **options):
        self.prompt, self.options, self.first_word, self.whole = prompt or PROMPT, options, first_word, whole
        self.history, self.turns, self.used = [], 0, time.time()
        self.warm, self.error = threading.Event(), None if keystore.load() else "There is no OpenRouter key yet"
        self.link, self.reading, self.read = None, None, ""
        self.warm.set()

    @classmethod
    def room(cls, keep=0):
        """Whether another request fits in this minute, with some kept free."""
        cls.sent[:] = [t for t in cls.sent if time.time() - t < 60]
        return len(cls.sent) + keep < PER_MINUTE

    def alive(self):
        return True

    def messages(self):
        """Old lists of controls are stale and would only confuse it, so earlier messages keep just their words."""
        old = [{**m, "content": m["content"].split("\nActive window:")[0]} if m["role"] == "user" else m for m in self.history[:-1]][-RECENT:]
        while old and old[0]["role"] != "user":
            old.pop(0)
        return [{"role": "system", "content": self.prompt}] + old + self.history[-1:]

    # --- how to talk to this host --------------------------------------------
    def _connect(self):
        return http.client.HTTPSConnection(HOST, timeout=(self.first_word or THINKING) + 1)

    def _path(self):
        return PATH

    def _headers(self):
        return {"Authorization": "Bearer " + keystore.load(), "Content-Type": "application/json"}

    def _renewed(self):
        """New headers after a 401, where signing in can go stale."""

    def _refused(self, status, raw):
        return Down({401: "The OpenRouter key was not accepted", 402: "The OpenRouter key has no credit left", 429: "The model is over its limit"}.get(status, f"The model is unavailable ({status})"))

    def _words(self, d, over):
        if d.get("error"):
            raise Down("The model stopped answering")
        return ((d.get("choices") or [{}])[0].get("delta") or {}).get("content")

    def _fetch(self, body, q, over):
        """Runs in a thread. Puts text on the queue, then None or an error."""
        try:
            headers = self._headers()
            for attempt in (0, 1):
                link, self.link = self.link, None
                link = link or self._connect()
                over.link, over.ended = link, False
                try:
                    link.request("POST", self._path(), body, headers)
                    r = link.getresponse()
                    if r.status == 401 and not attempt and (renewed := self._renewed()):
                        headers = renewed
                        link.close()
                        continue
                    break
                except (http.client.HTTPException, ConnectionError):  # an idle connection that was closed meanwhile
                    link.close()
                    if attempt or over.is_set():
                        raise
            if r.status != 200:
                raw = r.read(20_000)
                link.close()
                raise self._refused(r.status, raw)
            for line in r:
                if line.startswith(b"data: {"):
                    d = json.loads(line[6:])
                    if text := self._words(d, over):
                        q.put(text)
            if self.needs_end and not over.ended:
                raise self.fault("The answer broke off")
            if not over.is_set():
                self.link = link
            q.put(None)
        except Exception as e:
            q.put(e if isinstance(e, RuntimeError) else self.fault(f"The model could not be reached ({type(e).__name__})"))

    def ask(self, text, picture, check, think=False):
        if self.error:
            raise Down(self.error)
        self.cancel()
        if not self.room():
            raise Down("Nemotron's free limit for this minute is reached")
        self.sent.append(time.time())
        self.turns, self.used, self.read = self.turns + 1, time.time(), ""
        self.history.append({"role": "user", "content": text})
        body = {"model": MODEL, "stream": True, "max_tokens": 1000, "temperature": 0, "reasoning": {"max_tokens": 250} if think else {"enabled": False}, "messages": self.messages(), **self.options}
        q, self.reading = queue.Queue(), threading.Event()
        threading.Thread(target=self._fetch, args=(json.dumps(body), q, self.reading), daemon=True).start()
        return self._reply(q, check, self.first_word or (THINKING if think else FIRST_WORD))

    def _reply(self, q, check, patience):
        start = time.time()
        while True:
            check()
            try:
                x = q.get(timeout=0.02)
            except queue.Empty:
                if time.time() - start > (self.whole if self.read else patience):
                    raise self.fault("The model did not answer in time")
                continue
            if isinstance(x, Exception):
                raise x
            if x is None:
                if not self.read.strip():
                    raise self.fault("The model gave an empty answer")
                self.cancel()
                return
            self.read += x
            yield x

    def cancel(self):
        """Close the last exchange. Words nobody read never happened, as far as the model is told."""
        if not self.reading:
            return
        self.reading.set()
        link, self.reading = getattr(self.reading, "link", None), None
        if link and link is not self.link:
            link.close()
        if self.read.strip():
            self.history.append({"role": "assistant", "content": self.read.strip()})
        elif self.history:
            self.history.pop()

    def close(self):
        self.cancel()
        if self.link:
            self.link.close()
