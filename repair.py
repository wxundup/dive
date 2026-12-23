"""People change their mind while they talk: "open Google, actually never mind, open Spotify". This finds what still counts, on this PC and without a model.

Only what is certain is cut away. Where the words alone do not tell, the whole sentence stays and the model gets a note, see note().
Words that belong to a message or a title are left alone: "text Mira never mind about Friday".
"""
import re
from typing import NamedTuple

from intent import ASKS, COMMAND, STEP


class Mended(NamedTuple):
    text: str     # what still counts
    dropped: str  # what they took back
    how: str      # none, all, last (a part went) or fix (a detail was corrected, the model works out which)


_GAP = r"[\s,.;:!?…-]+"
_REST = r"(?=$|[,.;:!?…-]|\s)"
_LAST = r"(?:(?:that|the|this) )?(?:very )?last (?:one|part|bit|thing|step|sentence|request|command|word)s?"
_IT = r"(?:that|this|it|those|them|all that|all of (?:that|it|this)|everything|(?:that|the|this) whole thing)"
_SAID = r"(?:what|everything|that|the thing|all)?\s?(?:that )?i (?:just |even |ever )?(?:said anything|said|asked|told you|mentioned)(?: (?:that|this|it|anything|before|earlier|just now|so far))?"
# The whole request goes: said about everything so far
_WHOLE = (rf"never ?mind(?: {_IT}(?! (?:one|\w+ing)\b))?|forget (?:about )?(?:{_SAID}|{_IT})|(?:let me |let's |i'll |i want to )?(?:start (?:over|again)|try (?:that )?again)|i(?:'ve| have)? changed my mind|(?<!\bto )(?:just kidding|hold off(?: on (?:that|it))?|(?:i'd|i would) rather (?:not|you didn't))(?=\W*$)|(?:please )?(?:don't|do not|dont) (?:do (?:{_IT}|anything)|bother)|disregard (?:{_SAID}|{_IT})"
          rf"|ignore (?:{_SAID})|scratch (?:{_SAID}|all (?:of )?that|everything|(?:that|the|this) whole thing)")
# What was just said goes: how much of it, the words around it tell
_JUST = r"(?:(?:please )?disregard(?=\W*$))|(?:scratch|scrap|strike|cancel|ignore|delete what i said|undo what i said)(?: (?:that|this|it))|(?:i |i'll )?take (?:that|it) back"
_ONLY_LAST = rf"(?:scratch|strike|cancel|ignore|forget(?: about)?|never ?mind|skip|drop|leave out|disregard|not|without|except(?: for)?|remove) {_LAST}"
_TURNS = r"no|nope|nah|wait|actually|hold on|hang on|hold up|or|oh|oops|whoops|my bad|my mistake|sorry|well|uh|um|you know what|okay|ok|but|and|so|just|please|eh|er|erm|ah|on second thoughts?|hmm"
_ENDS = r"(?:no|wait|actually|oh|nah|hold on|hang on)(?:[\s,.;:!?…-]+(?:no|wait|stop|actually|hold on|hang on|nah|oh|uh|um|sorry|please|nope))+|(?:(?:uh|um)[\s,]+)?(?:no|nope|nah)[\s,]+leave it|(?:(?:actually|no|nah|wait|oh|stop|hang on|hold on|you know what)[\s,]+)+(?:please )?(?:don't|do not|dont)(?: do (?:it|that|this)| \w+ anything(?: yet| at all| after all)?)?|on second thoughts?|oops|whoops|my bad|my mistake"
_FIXES = r"(?:or |and )?(?:i mean|i meant)(?: to say)?|or (?:rather|actually|no|wait)|rather|actually|no|nope|nah|sorry|wait|hold on|hang on|make that|correction|not that|scratch"
_KINDS = [("last", _ONLY_LAST), ("whole", _WHOLE), ("just", _JUST), ("turn", _ENDS), ("soft", _FIXES)]
_named = lambda kinds: "|".join(f"(?P<{k}>{p})" for k, p in _KINDS if k in kinds)
CUE = re.compile(rf"(?:(?<=^)|(?<=[\s,.;:!?…-]))(?:(?P<lead>(?:(?:{_TURNS}){_GAP})*)(?:{_named(('last', 'whole', 'just'))})|{_named(('turn',))}|(?P<before>(?:(?:{_TURNS}){_GAP})*?)(?:{_named(('soft',))})){_REST}", re.I)
TAIL = re.compile(rf"^(?:{_GAP}(?:{_TURNS}|instead|thanks|thank you|dive|{_WHOLE}|{_JUST}|{_ENDS}|not that|don't|do not|cancel|stop))*[\s,.;:!?…-]*$", re.I)
REMARK = re.compile(r"^\W*(?:leave (?:it|that)(?: (?:as it is|alone|there))?|(?:it|that)'s (?:fine|okay|ok|nothing|all right)|don't worry(?: about it)?|i(?:'ll| will| can|'ve|'m)? (?:just )?(?:do|did|got|have|found|fixed|done|doing) (?:it|that)(?: (?:myself|already|now))?|don't \w+ (?:it|that|them))\W*$", re.I)  # "never mind, I'll do it myself"
BACK = re.compile(rf"^\W*(?:(?:{_TURNS}|hey|dive){_GAP})*(?:{_ONLY_LAST}|{_WHOLE}|{_JUST}|{_ENDS}|(?:(?:no|actually|wait){_GAP})+(?:not {_IT}|cancel|stop {_IT})|not that)", re.I)
MERE = re.compile(r"^\W*(?:oops|whoops|my bad|my mistake|on second thoughts?|sorry|oh|\W)+$", re.I)  # says sorry, takes nothing back

# "that" can also begin the next words: "cancel that order", "forget it ever happened", "never mind the gap"
GOES_ON = re.compile(r"^\s+(?!and\b|but\b|then\b|so\b|just\b|please\b|instead\b|actually\b|let's\b|let\b|i\b|can\b|could\b|no\b|wait\b|sorry\b|thanks\b)\w+", re.I)
ABOUT = re.compile(r"^\s+(?:about|the|what|if|how|when|my|your|his|her)\b", re.I)
_WHO = r"(?:to )?(?:(?:my|the|our) )?[\w'-]+(?: (?:group )?(?:chat|team|channel))?(?: and [\w'-]+)?"
TEXT = re.compile(rf"^(?:(?:please|now|okay|ok|and|then|can you|could you|will you|just|also){_GAP})*(?:"
                  rf"(?:text|message|tell|email|dm|whatsapp|ask|answer|remind) {_WHO}|(?:reply|respond|write|text|send|say)(?: (?:back )?to {_WHO})|send {_WHO} (?:a|the|another) (?:message|text|email|note|mail|dm)"
                  r"|(?:write|type|say|reply|post|comment|tweet|sing|search|google|look up|find|play|put on|translate|spell|call it|name it|rename it to|title it|send|add|note down|put)(?: down| in| for| the words?)?)"
                  r"(?P<link>\s+(?:that|saying|which says|and say|to say|with|this))?(?P<said>.*)$", re.I | re.S)
QUOTED = re.compile(r"^\W*(?:dictate\b|.*\bthe (?:following )?(?:sentence|words?|phrase|line)s?\s+\w)", re.I | re.S)  # "type the words forget it": all of it is theirs to dictate
DIRECT = re.compile(r"^\W*(?:(?:please|now|and|then|can you|could you)\W+)*(?:type|write|say|post|put|add|comment)\b", re.I)
NAMING = re.compile(r"\b(?:called|named|titled|says?|saying|for|of|about|quote|type|write|play|spell|word|words|phrase|song|songs|track|album|movie|film|book|show|band|lyrics|title|text|message|tell)$", re.I)
POINTS_BACK = re.compile(r"\b(?:(?<!time is )it|(?:that|this)(?=\W*$|\s+(?:one|to|in|on|into|instead|with)\b)|them|those|the other|the same|both|another one|the \w+ one)\b", re.I)
NEW = re.compile(r"^(?:(?:and|but|so|then|just|instead|please|now|okay|ok|let's|can you|could you|i want you to|i want to|i'd like you to|go ahead and|you can|dive|hey dive)[\s,]+)*", re.I)
CLEAR = re.compile(r"(?:open|close|play|go|scroll|search|set|type|write)\b(?=.*\w)", re.I).match  # surely a new request, straight after "cancel that"
SPLIT = re.compile(rf"(?:\s*[,.;]\s*(?:and\s+then|and|then|after that)?|\s+(?:and\s+then|and|then|after that))\s*,?\s+(?={STEP})", re.I)


def _asks_for(words):
    return bool(re.match(STEP, words, re.I) or COMMAND.match(words) or ASKS.match(words) or re.match(r"(?:what|who|how|where|when|why)(?:'s| )", words, re.I))


def _steps(text):
    """[(from, to)] of the separate requests in it."""
    cuts = list(SPLIT.finditer(text))
    return list(zip([0, *(c.end() for c in cuts)], [*(c.start() for c in cuts), len(text)]))


def _tidy(text):
    return text.strip(" ,;:-…").rstrip(".").strip(" ,")


def _join(*parts):
    return ", ".join(p for p in map(_tidy, parts) if p)


def _verb(words):
    m = re.match(STEP, words, re.I)
    return m[0].lower() if m else ""


def _is_text(before, cue, after, stopped):
    """Do these words belong to what they dictate, search or play? True, False, or None when they may."""
    begin = _steps(before)[-1][0]
    lead = re.sub(r"\b(?:please|and|so|just)\b|\W", "", (cue["lead"] or cue["before"] or "").lower())
    m, plain = TEXT.match(before[begin:]), not lead and not cue["just"] and not cue["last"]
    if cue["turn"] and " " in cue["turn"].strip():
        plain = False
    if QUOTED.match(before[begin:]):
        return True
    if NAMING.search(before.rstrip()) and not stopped and not lead:
        return True
    if not m:
        return False
    said = m["said"].strip(" ,.;:")
    if said.lower() in ("", "to", "that", "i"):
        return not stopped and bool(said or m["link"] or plain or cue["turn"] or DIRECT.match(before[begin:])) or plain and bool(after) and not (stopped and cue["soft"])
    if ABOUT.match(after):
        return True
    if stopped or not plain:
        return False
    return None


def mend(text):
    """What still counts of one spoken sentence, once everything they took back is gone."""
    whole, dropped, how, at = text, [], "none", 0
    named = _named_part(text)
    if named is False:
        how = "fix"
    elif named:
        if not named[0]:
            return Mended("", named[1], "all")
        text, how = named[0], "last"
        dropped.append(named[1])
    while m := CUE.search(text, at):
        before, after = text[:m.start()], text[m.end():]
        stopped = bool(re.search(r"[,.;:!?…-]\s*$", before))
        kind = next(k for k, _ in _KINDS if m[k])
        soft = m["soft"].lower() if m["soft"] else ""
        cut_in = bool(re.match(r"\s*[,.;:!?…-]", after))  # a pause after it too
        at = m.end()
        lead = re.sub(r"\W+", " ", (m["lead"] or m["before"] or "").lower()).split()
        if not _tidy(before) or re.fullmatch(rf"\W*(?:(?:{_TURNS}|hey|dive)\W*)*", before, re.I):
            if takes_back(text):
                return Mended("", _join(*dropped) or _tidy(whole), "all")
            continue  # it begins with this, so it is about something before this sentence
        if kind in ("whole", "just") and GOES_ON.match(after) and not (CLEAR if re.match("cancel|ignore", m["just"] or "", re.I) else _asks_for)(NEW.sub("", after.strip(), count=1)):
            if ABOUT.match(after):  # "never mind the volume": which part is that?
                how = "fix" if kind == "whole" and not _is_text(before, m, after, stopped) else how
                continue
            struck = re.match("scratch|strike", m["just"] or "", re.I)
            if kind == "just" and not (struck and (stopped or re.match(r"\s+(?:at|to|in|on|for|make)\b", after, re.I))) or re.match(r"\s+(?:off|from)\b", after, re.I):
                continue  # "cancel that order", "scratch that off the list"
        ours = _is_text(before, m, after, stopped)
        if ours or kind == "soft" and not _soft(soft, lead, before, after, stopped, cut_in):
            continue
        if ours is None:
            how = "fix"
            continue
        rest = NEW.sub("", after.strip(" ,.;:!?…-"), count=1)
        steps = _steps(before)
        if kind == "last":
            dropped.append(_tidy(before[steps[-1][0]:]))
            kept = before[:steps[-1][1]][:steps[-2][1]] if len(steps) > 1 else ""
            text, how = _join(kept, rest), "last"
            at = len(_tidy(kept))
            if not text:
                return Mended("", _join(*dropped), "all")
            continue
        ending = TAIL.match(after) is not None or kind != "soft" and len(steps) == 1 and REMARK.match(after) is not None
        if ending:
            if kind == "soft" and not (soft in ("not that", "scratch") or lead and soft in ("no", "nope")):
                continue
            return Mended("", _join(*dropped, before), "all")
        if not rest:
            continue
        nxt = CUE.search(after)
        new = NEW.sub("", (after[:nxt.start()] if nxt and _tidy(after[:nxt.start()]) else after).strip(" ,.;:!?…-"), count=1)
        same = bool(_verb(new)) and _verb(new) == _verb(before[steps[-1][0]:])
        back = re.match(r"(?:make (?:it|that|this)|leave|keep)\b", new, re.I) or POINTS_BACK.search(new) and (same or kind == "soft" and not lead or re.match(r"(?:make|set|turn|change|use|try|call)\b", new, re.I))  # "make it five" needs what came before. "Rename it" gets a note
        fresh = _asks_for(new) and not back and not (soft in ("wait", "hold on", "hang on") and not lead)
        if re.search(r"start (?:over|again)|try", m["whole"] or "", re.I) and _asks_for(new):
            fresh = True
        everything = kind == "whole" or re.match(r"\W*just\b", after, re.I) or "second thought" in (m["turn"] or "").lower()
        if fresh and (everything or len(steps) == 1) and (kind != "soft" or soft != "actually" or lead or _verb(new) == _verb(before[steps[-1][0]:]) or not _verb(before)):
            dropped.append(_tidy(before))
            text, how, at = rest, "last", 0
        elif fresh and same:
            dropped.append(_tidy(before[steps[-1][0]:]))
            kept = _tidy(before[:steps[-2][1]])
            text, how, at = _join(kept, rest), "last", len(kept)
        else:
            how = "fix"
    if how == "none":
        return Mended(whole, "", "none")
    return Mended(_tidy(text) if dropped else text, _join(*dropped), how)


NAMED = re.compile(rf"(?P<lead>(?:(?:{_TURNS}){_GAP})*)(?P<how>(?:never ?mind|forget(?: about)?|scratch|strike|skip|drop|cancel|ignore|leave out|not|leave|keep) (?:the |that |my )?(?P<what>[\w']+(?: [\w']+){{0,3}}?)(?: (?P<unit>part|bit|half|step|one|alone))?"
                   rf"|(?:don't|do not|dont) (?P<verb>\w+) (?P<thing>[\w' ]+))\W*$", re.I)
_AND = re.compile(r"\s*[,.;…]*\s+(?:and\s+then|and|then)\s+|\s*[,.;…]+\s+", re.I)
_DOUBT = re.compile(r"\b(?:no|nah|wait|actually|hold on|hang on|oh|uh|um|hmm|sorry|second thoughts?|you know what|oops)\b", re.I)
_SMALL = {"the", "that", "a", "an", "my", "it", "one", "this", "them", "about", "of"}


def _named_part(text):
    """"Turn it down and pause the music, never mind the music": (what stays, what went), when they name exactly the last part."""
    for i in (m.end() for m in re.finditer(r"[\s,.;:!?…-]+", text)):
        m, before = NAMED.match(text, i), text[:i]
        if not m or not (_DOUBT.search(m["lead"]) or re.search(r"[,.;…-]\s*$", before) and re.match(r"never|forget|scratch|strike", m["how"], re.I)) or QUOTED.match(before):
            continue
        if not re.search(r"\w", before) or TEXT.match(before) and re.match("not|keep|leave", m["how"], re.I):
            continue
        ends = [(a.start(), a.end()) for a in _AND.finditer(before)]
        cuts = [(a, b) for a, b in zip([0, *(e for _, e in ends)], [*(s for s, _ in ends), len(before)]) if re.search(r"\w", re.sub(r"\b(?:and|then|um|uh|hmm)\b", "", before[a:b], flags=re.I))]
        what = [w[:4].lower() for w in re.findall(r"\w+", m["what"] or m["thing"]) if w.lower() not in _SMALL]
        said = [[w[:4].lower() for w in re.findall(r"\w+", before[a:b])] for a, b in cuts]
        if m["what"] and m["unit"] and what in (["firs"], ["seco"], ["thir"], ["last"]):
            hits = [{"firs": 0, "seco": 1, "thir": 2, "last": len(cuts) - 1}[what[0]]]
        elif m["verb"]:
            hits = [k for k, s in enumerate(said) if s and s[0] == m["verb"][:4].lower() and all(w in s for w in what)]
        else:
            hits = [k for k, s in enumerate(said) if what and all(w in s for w in what)]
        if hits == [len(cuts) - 1]:
            return _tidy(before[:cuts[-2][1]]) if len(cuts) > 1 else "", _tidy(before[cuts[-1][0]:])
        if len(hits) == 1 and hits[0] < len(cuts) - 1:
            return False
    return None


def _soft(word, lead, before, after, stopped, cut_in):
    """Small words that are often only words: "wait", "no", "actually", "sorry". Do they correct something here?"""
    last = re.sub(r"\W+$", "", before).split()[-1].lower()
    follow = re.match(r"\W*(\w+(?:'\w+)?)", after)
    follow = follow[1].lower() if follow else ""
    if word.endswith(("i mean", "i meant", "to say")):
        return bool(follow) and follow not in ("it", "that", "to", "well", "business", "by", "when", "is", "really", "seriously") and last not in ("what", "that", "do", "did", "does", "know", "if", "think", "how", "when", "say", "says")
    if word.startswith("or ") or word == "make that":
        return bool(follow)
    if word == "rather":
        return stopped and bool(follow) and follow not in ("than", "not")
    if word == "actually":
        return bool(follow) and (stopped or bool(lead) or last not in ("is", "are", "was", "were", "do", "does", "did", "i", "you", "it", "he", "she", "they", "we", "that", "to", "the", "a", "an", "and", "can", "could", "would", "will", "what", "not", "who", "which", "of", "has", "have"))
    doubt = [w for w in lead if w not in ("and", "but", "so", "just", "please", "or", "okay", "ok")]
    near = re.search(r"\b(?:to|in|at|for|on|as|by|from|with|is) (?:\w+ )?\w+$", before.rstrip(), re.I)  # "in Bergen no Trondheim"
    if word in ("no", "nope") and not stopped and not lead and last not in _BEFORE_NO and (near and last not in ("no", "the", "a") or follow == "the"):
        return bool(follow) and not (follow.endswith("s") and follow not in ("tuesdays",) and not after.strip()[:1].isupper()) and follow not in ("more", "one", "matter", "longer", "less", "need", "idea", "problem")
    if word == "sorry" and not stopped and follow:
        return last not in ("so", "very", "really", "am", "i'm", "im", "be", "feel", "say", "was", "are", "saying") and follow not in ("for", "about", "to", "that", "i", "i'm", "but", "we", "if", "my", "it", "it's", "you", "and")
    if word in ("no", "nope", "nah"):
        lead = doubt
        return (stopped or bool(lead)) and (cut_in or not after.strip() or bool(lead) or follow in ("not", "the", "make", "use", "it", "its", "it's", "that", "my", "i", "don't", *STEP_WORDS)) and last not in ("say", "says", "press", "click", "answer", "yes")
    if word in ("wait", "hold on", "hang on", "sorry", "correction", "scratch"):
        return stopped and cut_in and bool(follow)
    return stopped and (not follow or cut_in or follow in ("one", "the"))  # not that


_BEFORE_NO = {"with", "and", "are", "is", "has", "have", "say", "says", "there", "got", "or", "to", "be", "see", "get", "of", "in", "for", "at", "the", "a", "has", "means", "answer", "click", "press", "type", "write", "reply"}
STEP_WORDS = ("open", "close", "play", "go", "click", "write", "type", "search", "put", "set", "send", "find", "show")


def takes_back(text):
    """Is the whole sentence only there to call off what was just done or said? "Actually never mind", "wait no don't do that"."""
    m = BACK.match(text)
    return bool(m and TAIL.match(text[m.end():]) and not MERE.match(text))


def follows(before, text):
    """A sentence said right after a request, "no wait, open Spotify" after "open Google": what is left of both together. None when it takes nothing back."""
    m = CUE.match(text.strip())
    together = mend(f"{_tidy(before)}, {text.strip()}") if m and _tidy(before) else None
    return together if together and together.how != "none" else None


def note(m):
    """For the model: when the rules cannot tell what a correction replaces, when "it" stands for something in the part that went, or when such words are only text."""
    if m.how == "none" and any((c["whole"] or c["just"] or c["turn"]) and _is_text(m.text[:c.start()], c, m.text[c.end():], False) for c in CUE.finditer(m.text) if m.text[:c.start()].strip()):
        return "Words such as “never mind” or “scratch that” are part of the text they dictate, search or play here. Use them as they were said."
    return ("They changed their mind while saying this. Later words win: a correction such as “no wait”, “I mean” or “scratch that” replaces the part before it that it fits, "
            "and the rest of the request stays. Do only what they want in the end. If those words are part of a text they dictate, they stay in the text.") if m.how == "fix" else (
        f"Just before, they said {m.dropped!r} and took it back. Do not do that. It only tells what their words now point to.") if m.how == "last" and POINTS_BACK.search(m.text) else ""
