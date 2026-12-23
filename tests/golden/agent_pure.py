"""The parts of agent.py that only work with words, for crates/agent/tests/golden.rs."""
import re
from types import SimpleNamespace as NS
import agent as A
from agent_cases import CHAT, FORM, PAPER, WEB, APPS
from hands import Hands
from screen import View

TEXTS = """send it|Delete the file|remove|sign out now|log out|resend|install it|empty recycle bin|Continue|don't save|dont save|Save|save as|OK|okay then|finish line|your order|bank account|permanently|write hi but don't send it yet|write hi, don't send it|and hold off on sending it|hold off|don't post that for now.
I can't do that|I cannot|unable to|what do you mean|win+r|playpause|ctrl+v|volumeup|Discord|WhatsApp - Mira|T3Code|WindowsTerminal|cmd|cmd.exe|click the save button|press on help|select the second option|choose|what does this say|read the chart|look left|the third video|I can't see it|do not find|not visible|should I look at it
on my other screen|the middle one|streaming|clear the screen|move that away|I'm done|i'm done with it|i don't need it any more|close it|take the arrows off the screen|research how tea works|research this|can you do some research on tea and sleep|do deep research about it|please research the paper|include a chart|focus on sleep
draw it in excalidraw|show it on my screen|excali draw|tl draw|put a big red thing right here on the screen|done|**Done**|look.|`hold`|done now|Starting a new game to reach 256|I'll leave it|I'll do it|Okay, let me look|Opening the file is slow|opening it|Working on it takes time|Done.|Opened Mira's chat.|sent, but not all|I've saved it|all done
Sure, clicked it|try to win|reach ten points|get 500|until it ends|play snake|play a game|keep going|win|write this down yeah I can hear you now|and one two three hey mom come here|hi there you all|visualize it|show me how|a picture of tea|how many are there|what's that|who|where is it|look into it|pros and cons|best tea|this one|that thing|here
again|once more|the same|ugh, this again|it crashed again|not this again|do it again|that broke again|oh no|add more|at the end|next to it|loading|New Tab|untitled|example.org/a|example.org - Chrome|https://a|Tea - Chrome|about:blank|Tea|  |ÄÖÜ ñ 茶 tea|İstanbul Send ſend|send\u2028it|""".replace("\n", "|").split("|")
TEXTS += ["x" * 5000 + " delete it", "send " * 500, "“quoted” send", "\n\ndelete\n"]
PATTERNS = """RISKY MAY_COST COSTLY_PLACE SAVES NOT_YET REFUSES GLOBAL_KEY MESSAGING TERMINALS PRESS LOOKS CANNOT_SEE ELSEWHERE CLEAR RESEARCH ALSO_RESEARCH DRAW_THERE PLACED BARE ANNOUNCES CLAIMS GOAL TURNS VISUAL ONE_FACT IN_DEPTH POINTS AGAIN COMPLAINS LOADING""".split()
COMMANDS = """new tab|open a new tab|Close the tab.|reopen closed tab|next tab|previous tab|back|go forward|refresh|undo|redo that|copy|paste it|select everything|save it|play|pause the music|skip|next song|louder|turn the volume down|unmute it|minimise|maximize window|show me the desktop|please undo that please|Okay, scroll up a bit
scroll down a lot!|scroll sideways|press ctrl s|press control + alt + delete|hit page up|press the banana|press f5|click Help|tap on the Save button|select Brewing|click nothing|go to example.org|open tea.example.co/a?b=c|go to example.zz|open notepad|launch obs studio|start up spotify|open obs|switch to chrome|open garden|
what is 5 plus 5|37 times 43.4|100 divided by 0|search wikipedia for tea|google tea pots|turn on dark mode|untick dark mode|put Oslo in the city box|write it in the title|open notepad and spotify|open notepad and then new tab|go to the letter|  Undo  |UNDO|hey hey undo|\u00e9teindre""".replace("\n", "|").split("|")
ACTIONS = [{"a": k} for k in "click type key scroll drag hover set repeat each run learn use reflex mark unmark draw board show research wake open url focus wait look move say when ignore done hold dance".split()] + [
    {"a": "click", "id": 4}, {"a": "click", "id": "4"}, {"a": "click", "id": 99}, {"a": "click", "id": -1}, {"a": "click", "x": 210, "y": 20}, {"a": "click", "x": 1, "y": 1}, {"a": "click", "x": "a", "y": 1}, {"a": "click", "on": "Save"}, {"a": "click", "id": None, "x": 210, "y": 20},
    {"a": "hover", "on": "Save"}, {"a": "set", "on": "Volume", "value": 20}, {"a": "set", "id": 3, "value": 2.5}, {"a": "drag", "on": "Save"}, {"a": "drag", "path": [[1, 2]]}, {"a": "type", "text": "hé “x”"}, {"a": "type", "text": 5}, {"a": "type", "text": None}, {"a": "key", "k": "ctrl+s"}, {"a": "run", "name": "x"}, {"a": "run", "name": ""},
    {"a": "reflex", "goal": "win"}, {"a": "reflex", "goal": "win", "code": "x"}, {"a": "reflex", "goal": "win", "again": True}, {"a": "learn", "name": "x"}, {"a": "use", "name": "x"}, {"a": "repeat", "times": 3}, {"a": "open", "app": "Notes"}, {"a": "url", "u": "https://a"}, {"a": "focus", "title": "T"}, {"a": "move", "title": "T", "screen": 2},
    *[{"a": "mark", "shape": s, "id": 4} for s in ("arrow", "highlight", "underline", "text", "circle", None)], {"a": "mark", "find": "gold"}, {"a": "mark", "label": "here"}, {"a": "mark", "text": "t", "shape": "text"}, {"a": "mark", "id": 99}, {"a": "draw", "flow": {"nodes": ["a"]}}, {"a": "board", "edit": [1]}, {"a": "board", "add": [1]}, {"a": "show", "title": "Hours"},
    {"a": "wake", "phrase": "Hey"}, {"a": "when", "if": "it is"}, {"a": "say", "text": "Hi"}, {"a": "say", "text": 5}, {"a": "say", "text": True}, {"a": "say", "text": ["a", 1, None]}, {"a": "type", "text": {"b": 1.0}}]
REPLIES = [['{"a":"done"}'], ['{"a":"click","id":1}\n{"a":"done"}'], ['{"a":"click"', ',"id":1}', '{"a":"done"}'], ["done"], ["Done."], ["**look**"], ["I will do it\n", '{"a":"done"}'], ["```json\n{\"a\":\"done\"}\n```"], ['{"a":"type","text":"a}"', '}\n'], ['{"a":"type","text":"x\\n}"}'], ['{"b":1}\n{"a":2}\n{"a":"key"}'], ["{oops}\n", '{"a":"done"}'],
           ['{"a":"click"} {"a":"done"}'], ['{"a":"click"},{"a":"done"}'], ['{"a":"click"} x'], ["[1,2]"], [""], [], ["\n\n\n"], ['{"a":"type","text":"é茶😀"}'], ['{"a":"set","value":1.0}'], ['{"a":"set","value":1e400}'], ['{"a":"set","value":NaN}'], ['{"a":"type","text":"tab\there"}'], ['{"a":"x","a":"y"}'], ['{"a":"type","text":"' + "z" * 300], [c for c in '{"a":"click","id":12}\n{"a":"look"}'],
           ['  {"a":"done"}  \r\n'], ['{"a":"say","text":"\\ud83d\\ude00 \\u00e9"}'], ["hold\nignore\n"], ["two words\nsingle\n`code here`\n"], ['{"a":"click","id":1}}']]


def make():
    views = {n: View("", (400, 300), (0, 0), 1.0, n, 1, [tuple(e) for e in els], at=0) for n, els in (("form", FORM), ("chat", CHAT), ("paper", PAPER), ("web", WEB), ("empty", []))}
    hands = NS(windows=lambda: [(1, "List - Planner"), (2, "Letter.txt - Notepad")]); hands.apps = {n: n for n in APPS}
    hands.find_app = lambda name, strict=False: Hands.find_app(hands, name, strict)
    def groups(m): return None if not m else [m.start(), m.end(), list(m.groups())]
    things = [4, 2.5, "Ada", [10, 20], {"k": 1}, None, True]
    steps = ["$", "to $ and $", ["$", 1, {"at": "$"}], {"a": "click", "id": "$", "n": None}, 5]
    fields = ["Message @Mira", "Write to Tomas", None, "Search"]
    messages = TEXTS + ["see you at six to Mira", "hello to @Mira!", "to Mira", "come to Mira", "say hi to Oslo", "a b to tomas."]
    return {
        "system": A.SYSTEM, "persona": A.persona("You are Dive. You are Dive."),
        "patterns": {p: [[t, groups(getattr(A, p).search(t)), groups(getattr(A, p).match(t))] for t in TEXTS + messages[-6:]] for p in PATTERNS}, "texts": TEXTS,
        "only": [[t, fields, A.only_message(t, fields)] for t in messages] + [[t, [], A.only_message(t)] for t in messages],
        "wants": [[t, n, A.wants_picture(t, v)] for t in TEXTS for n, v in views.items()], "same": [[a, b, A.same(a, b)] for a, b in [("Save!", "save"), ("a_b", "a b"), ("", "!!"), ("É", "é"), ("a  b", "a-b"), ("ab", "a b"), ("ß", "SS")]],
        "views": {n: [list(e) for e in v.elements] for n, v in views.items()}, "apps": APPS, "windows": [t for _, t in hands.windows()],
        "fast": [[c, n, A.fast_actions(c, hands, views.get(n))] for c in COMMANDS for n in ("form", "web", None)],
        "lines": [[r, k, list(A.lines_to_actions(iter(r), k))] for r in REPLIES if "1e400" not in "".join(r) and "NaN" not in "".join(r) for k in ("a", "do")],
        "describe": [[a, n, A.describe(a, views.get(n))] for a in ACTIONS for n in ("form", None)],
        "with": [[s, t, A.Agent._with(s, t)] for s in steps for t in things],
    }
