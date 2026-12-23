"""Models on OpenRouter, paid per use. They see screenshots and speak the same actions as Haiku. Same interface as Haiku in agent.py."""
import json, queue, threading, time

import keystore
from nemotron import Down, Nemotron, unasked

# Measured with tests/brains.py, tests/coherence.py and tests/eyes.py. grid: points on 1000 by 1000 rather than in pixels.
# think: the least reasoning it accepts. sees: another model here that answers when a picture goes along, because it points better (22 of 24 against 16; Haiku has all 24).
MODELS = {
    "glm": {"id": "z-ai/glm-5.3-flash", "think": "minimal", "sees": "luna"},
    "luna": {"id": "openai/gpt-6-luna"},
    "deepseek": {"id": "deepseek/deepseek-v4.1-flash-1214", "grid": True},
    "qwen": {"id": "qwen/qwen4-35b-a3b", "grid": True, "examples": True, "order": ["coreweave", "deepinfra", "morph"]},
}
PIXELS = "- Coordinates are pixels in the screenshot."
GRID = ("- Coordinates are on a grid of 1000 by 1000 laid over the screenshot: x runs from 0 at the left edge to 1000 at the right edge, "
        "y from 0 at the top to 1000 at the bottom.")  # what it was trained on; with pixels it misses two clicks out of three

WHOLE_COMMAND = """

Write the whole command in one reply, one line per step, and end it with done, or with look if the rest needs a new picture. A reply that is only the first step is too short.
Command: Look for red shoes in the shop's search (3 edit 'Search products')
{"a":"type","id":3,"text":"red shoes","clear":true}
{"a":"key","k":"enter"}
{"a":"done"}
Command: Ask Priya if she is coming (5 item 'Priya', no message field for her in the list yet)
{"a":"click","id":5}
{"a":"look"}
Command: Add a tag called Urgent (8 button 'Add tag', which opens a box to type in)
{"a":"click","id":8}
{"a":"type","text":"Urgent"}
{"a":"key","k":"enter"}
{"a":"done"}
To pick something in a dropdown: click it, then look, then click the choice by its name. Open a file or folder with "count":2. Close a tab by clicking it, then ctrl+w. Save, send or submit only when the command says so."""


def writes_code(text):
    """The answer is a reflex (reflex.py), which takes longer to write than a list of steps."""
    return "Write the reflex now." in text or "The reflex ran" in text


def to_pixels(a, view):
    a, (wide, tall) = dict(a), view.size
    for k, size in (("x", wide), ("x2", wide), ("y", tall), ("y2", tall)):
        if a.get(k) is not None:
            a[k] = float(a[k]) * size / 1000
    if a.get("path"):
        a["path"] = [[float(p[0]) * wide / 1000, float(p[1]) * tall / 1000] for p in a["path"]]
    if a["a"] in ("mark", "draw", "board"):
        def place(d, all_=False):
            d = dict(d)
            for k, size in (("w", wide), ("h", tall), ("dx", wide), ("dy", tall), ("size", wide)) + ((("x", wide), ("x2", wide), ("y", tall), ("y2", tall)) if all_ else ()):
                if d.get(k) is not None:
                    d[k] = float(d[k]) * size / 1000
            if d.get("points"):
                d["points"] = [[float(p[0]) * wide / 1000, float(p[1]) * tall / 1000] for p in d["points"]]
            return d
        a = place(a)
        for k in ("items", "add", "edit"):
            if isinstance(a.get(k), list):
                a[k] = [place(d, True) if isinstance(d, dict) else d for d in a[k]]
    if a["a"] in ("repeat", "each") and isinstance(a.get("do"), list):
        a["do"] = [to_pixels(x, view) if isinstance(x, dict) and "a" in x else x for x in a["do"]]
        if a["a"] == "each" and all(isinstance(p, (list, tuple)) and len(p) == 2 for p in a.get("of") or [0]):
            a["of"] = [[float(p[0]) * wide / 1000, float(p[1]) * tall / 1000] for p in a["of"]]
    return a


def scaled(actions, view, command="", grid=True):
    """From the grid to pixels of the picture, for models that need it. Leaves out a save nobody asked for, and stops at deleting unasked."""
    for a in actions:
        if a["a"] in ("double", "doubleclick", "double_click"):
            a = {**a, "a": "click", "count": 2}
        if a["a"] == "reflex":  # its code speaks of places too, so those are converted while it runs
            yield {**a, "grid": grid}
            continue
        try:
            a = to_pixels(a, view) if grid else a
            hit = None
            if a["a"] == "click" and str(a.get("id", "")).isdigit() and int(a["id"]) < len(view.elements):
                hit = view.elements[int(a["id"])][:2]
            elif a["a"] == "click" and a.get("x") is not None and (name := view.label_at(*view.to_screen(a["x"], a["y"]))):
                hit = next(e[:2] for e in view.elements if e[1] == name)
        except (TypeError, ValueError, IndexError):
            yield {"a": "bad", "why": "a place is not a number"}
            continue
        extra = unasked(hit[1], hit[0], command) if hit else None
        if extra == "save":
            continue
        if extra == "destroy":
            yield {"a": "bad", "why": f"{hit[1]!r} destroys something and the user did not ask for that"}
            return
        yield a


WEB = [{"type": "openrouter:web_search", "parameters": {"max_results": 6, "max_uses": 5}}, {"type": "openrouter:web_fetch", "parameters": {"engine": "openrouter", "max_uses": 8, "max_content_tokens": 9000}}]


class Cloud(Nemotron):
    broad = False
    FIRST, WHOLE = 3.5, 15  # seconds before the stronger model takes over

    def __init__(self, system, model):
        self.model, self.about = model, MODELS[model]
        prompt = system.replace(PIXELS, GRID) if self.about.get("grid") else system
        super().__init__(prompt + (WHOLE_COMMAND if self.about.get("examples") else ""), first_word=self.FIRST, whole=self.WHOLE)

    def _system(self):
        """The examples point at numbered controls. Beside a picture without a list they only distract."""
        return self.prompt if self.listed else self.prompt.replace(WHOLE_COMMAND, "")

    listed, cost, out = True, 0.0, 0  # dollars and written tokens so far, for the tests

    @classmethod
    def room(cls, keep=0):
        return True

    tools = None  # OpenRouter's own web search and page reader for research, see research.py. Billed per use
    saw = staticmethod(lambda kind, value: None)

    def _words(self, d, over):
        if use := d.get("usage"):
            self.cost, self.out = self.cost + (use.get("cost") or 0), self.out + (use.get("completion_tokens") or 0)
        for note in ((d.get("choices") or [{}])[0].get("delta") or {}).get("annotations") or []:
            self.saw("found", (note.get("url_citation") or {}).get("url"))
        return super()._words(d, over)

    def messages(self):
        """Only the last two pictures and lists count. Older ones are stale and cost money."""
        out, fresh = [], 2
        for m in reversed(self.history):
            text, picture = m["content"], m.get("picture")
            if m["role"] == "user":
                text, picture = (text, picture) if fresh else (text.split("\nActive window:")[0], None)
                fresh = max(0, fresh - 1)
            out.append({"role": m["role"], "content": [{"type": "image_url", "image_url": {"url": "data:image/jpeg;base64," + p}} for p in ([picture] if isinstance(picture, str) else picture or [])] + [{"type": "text", "text": text}]})
        return [{"role": "system", "content": self._system()}] + out[::-1]

    def ask(self, text, picture, check):
        if self.error:
            raise Down(self.error)
        self.cancel()
        self.listed = "(none readable" not in text
        self.turns, self.used, self.read = self.turns + 1, time.time(), ""
        self.history.append({"role": "user", "content": text, "picture": picture})
        now = MODELS[self.about["sees"]] if picture and "sees" in self.about else self.about
        spare = {"models": [now["id"], MODELS[self.about["sees"]]["id"]]} if now is self.about and "sees" in now else {"model": now["id"]}  # OpenRouter goes to the second when the first is down
        codes = writes_code(text)
        self.whole = 45 if codes else self.WHOLE
        body = {**spare, "stream": True, "max_tokens": 3500 if codes else 1200, "temperature": 0, "messages": self.messages(), "usage": {"include": True},
                "reasoning": {"effort": now["think"]} if "think" in now else {"enabled": False},
                "provider": {"data_collection": "deny", "max_price": {"prompt": 0.5, "completion": 2.5}, **({"order": now["order"]} if "order" in now else {"sort": "latency"})}}
        if self.tools:
            self.saw("search", "")
            self.whole = 240
            body.update(tools=self.tools, max_tool_calls=14, max_tokens=5000)
        q, self.reading = queue.Queue(), threading.Event()
        threading.Thread(target=self._fetch, args=(json.dumps(body), q, self.reading), daemon=True).start()
        return self._reply(q, check, 150 if self.tools else 12 if codes else self.first_word)
