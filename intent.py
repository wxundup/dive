"""Decides, on this PC and without a model, whether something heard was meant for Dive.

This is what makes constant listening free: speech that is not for Dive is dropped here and never reaches a model.
"""
import re

import wake

STOP = re.compile(r"^(?:(?:no|okay|ok|hey|please)[, ]+)*(?:stop|cancel|abort|quit it|halt|never ?mind|forget it|hold on|hang on|wait|pause)"
                  r"(?:[, ]+(?:stop|cancel|it|that|this|wait|please|now|a (?:second|sec|minute|moment)))*$", re.I)
CHANGE = re.compile(r"^(?:(?:and|oh|so|but|then|now|okay|ok|uh|um|also)[, ]+)*(?:no\b|nope|not (?:that|this|the|like|there|now|yet)|wait\b|stop\b|actually|instead|rather|i mean|i meant|i said|"
                    r"i want|i wanted|that's not|that's wrong|wrong|don't|do not|after that|when you're done|use\b|sorry|the other|try\b|make it|scratch (?:that|this|the)\b|strike that|forget (?:that|it|about|what|the)\b|cancel (?:that|it|the last)\b|ignore (?:that|what)\b|i take (?:that|it) back|on second thought|"
                    r"continue|carry on|never ?mind|disregard|keep going|go on|resume|do (?:it|that|the|this)|once more|again\b|same\b|the same|swap|call it|bigger|smaller|louder|higher|lower|(?:a bit|a little|much|one) more|more\b|less\b|"
                    r"(?:a bit|a little) (?:more|less|lower|higher|up|down|bigger|smaller|to the))", re.I)
PLAINLY = re.compile(r"^(?:(?:and|now|oh|okay|ok|also|then|please|no)[, ]+)*(?:do (?:it|that|the same|this)|again|once more|(?:do )?(?:the )?same|the other|make it|use|undo|swap)\b", re.I)  # an instruction, whoever says it
ADDS = re.compile(r"^(?:and|also|then|on the|in the|to the|with\b)\b(?:\W+\w+){2}", re.I)  # may well go on with the last request, or be plain talk
VERB = (r"(?:open|close|play|pause|skip|search|find|look up|google|go to|go back|click|double click|right click|type|write|scroll|press|hit|"
         r"select|copy|paste|undo|redo|save|switch|show|hide|minimi[sz]e|maximi[sz]e|mute|unmute|turn|start|launch|stop|send|reply|tell(?! me)|delete|"
         r"move|drag|rename|create|make|add|set|check|read|tell me|what's on|what is on|next|previous|refresh|reload|new tab|zoom|"
         r"fill|put|enter|clear|download|answer|summari[sz]e|explain this|draw|sketch|circle|highlight|underline|annotate|calculate|compute|work out|translate|visuali[sz]e|research|look into|investigate|compare|compile|text|message|email|remind me|schedule|resize|rewrite|install|uninstall|lock|restart|take a screenshot)\b")
COMMAND = re.compile(r"^(?:(?:please|now|okay|ok|so|and|then|can you|could you|would you|will you)[, ]+)*"
                     + VERB, re.I)
# Questions a PC can answer. Not "how are you" or "what did she say": those are for people
QUESTION = re.compile(r"^(?:(?:please|now|okay|ok|so|and|then|also|wait)[, ]+)*(?:(?:what|who|when|where|why|how|which)(?:'s| is|'re)?\b(?:\W+\w+)|(?:is|are|does|do|did|will|has|can|was) (?:it|there|this|the|my|any|i)\b(?:\W+\w+))", re.I)
PEOPLE = re.compile(r"\b(?:you(?! (?:open|close|find|show|play|search|write|type|scroll|read|turn|make|set|tell me|look|check|send|move|click|switch|start|stop|put))|your|yours|he|she|we|us|our|bro|dude|babe|honey|mom|dad|guys|man|sweetie|buddy)\b", re.I)
# A verb Dive knows, but a thing only a person can handle: "open the door"
BY_HAND = re.compile(r"\b(?:door|fridge|oven|stove|kettle|dishes|dishwasher|laundry|trash|garbage|dinner|lunch|breakfast|coffee|tea|sandwich|bed|car|bike|keys|dog|cat|baby|curtains?|blinds?|shoes|jacket|to sleep|to school|to work|to hell|shopping with|nice|sure|fun of|sense|over here|a seat|a break|care|attention|a deep breath)\W*$|^(?:please )?(?:go (?:away|on|home|ahead)|come|look at|give me|hand me|pass|bring|send (?:him|her|them) (?:in|over|away)|tell me (?:about (?:it|that|your)|more)|move over|turn around|put (?:it|that) (?:down|away|back)|make (?:sure|up)|play with|start (?:over|again)|check (?:it|this|that) out|open up|stop (?:it|that))\b", re.I)
# Answers to "may I do this?". Whole sentences made of these count, in any order: "yeah sure go ahead", "nah don't send it".
_THING = r"(?: (?:it|that|this|them|those|all of (?:it|them)|the (?:message|script|file|files|email|mail|order|command|thing)))?"
_DO = r"(?:do|send|run|delete|remove|submit|post|publish|buy|order|install|uninstall|pay|press|click|open|save|execute|launch|start|erase|empty|allow|approve|accept|confirm|authori[sz]e|permit|grant)"
AGREES = re.compile(rf"(?:(?:yes|yeah|yep|yup|yea|ya|yah|aye|uh[- ]?huh|mm[- ]?hmm|mhm)(?: (?:you (?:can|may)|i (?:do|am)|please|sir|do))?|sure(?: thing)?|okay|ok|k|alright|all right|fine|absolutely|definitely|certainly|of course|totally|affirmative|correct|exactly|perfect|great|good|cool"
                    rf"|go(?: right)? ahead(?: and {_DO}{_THING})?|go for it|go on(?: then)?|be my guest|proceed|continue|please do|please|why not|let's (?:do it|go)|make it (?:so|happen)|(?:you )?(?:can|may) {_DO}{_THING}|(?:you have|you've got) my (?:permission|approval|okay|ok)|permission granted"
                    rf"|(?:i|i'll|i will|i'd) {_DO}{_THING}|(?:please |just |then )*{_DO}{_THING}(?: (?:once|anyway|then))?|allowed|approved|accepted|confirmed|granted|(?:(?:that's|that is|it's|that|it|this|this is|all|everything|sounds|looks|i'm|that sounds|that looks|it looks|it sounds|looks like it's) (?:is )?(?:fine|okay|ok|good|great|right|correct|perfect|alright|all right|cool|works)|works)(?: (?:with|by|for|to) me)?|i'm (?:sure|okay with (?:it|that)|fine with (?:it|that)))$", re.I)
WEAK = re.compile(r"^(?:yes|yeah|yep|yup|yea|ya|sure|okay|ok|alright|all right|fine|right|good|great|perfect|exactly|uh[- ]?huh|mm[- ]?hmm|mhm|please|k|cool|correct|continue|go on)(?: (?:yes|yeah|sure|okay|ok|please))*$", re.I)  # said all the time, also to other people
REFUSAL = re.compile(rf"(?:no+|nope|nah|naw|na|negative|never|(?:please )?(?:don't|do not|dont)(?: (?:you )?(?:dare|even|ever|please))?(?: {_DO}{_THING})?|cancel{_THING}|stop{_THING}|abort{_THING}|den(?:y|ied){_THING}|declined?{_THING}|reject(?:ed)?{_THING}|refused?{_THING}|block{_THING}|disallow{_THING}|dismiss{_THING}|skip{_THING}|drop{_THING}|leave (?:it|that|them)(?: (?:alone|be))?|forget(?: about)? (?:it|that)|never ?mind"
                     rf"|not (?:now|yet|this|that|today|really|okay|ok|allowed|approved|this time|that one|right now)|absolutely not|definitely not|certainly not|of course not|hell no|no way|no thanks|no thank you|i'd rather not|i don't want (?:to|that|it|this)|i don't think so|i do not want (?:to|that|it)|that's (?:wrong|not right|not okay|not it|not what i (?:want|wanted|meant|said))|wrong|bad idea|i changed my mind|changed my mind|keep (?:it|them))$", re.I)
PADDING = re.compile(r"^(?:oh|uh|um|hmm|hm|well|so|and|then|now|just|hey|man|bro|dude|buddy|thanks|thank you|please|really|actually|you know|i mean|i think|i guess|dive|again|right now|this time|for now|for me|like|once|anyway|totally|very|do)$", re.I)
THINKING = re.compile(r"^(?:(?:uh|um|oh|okay|ok|just|please)[, ]+)*(?:wait|hold on|hang on|hold up|one (?:sec|second|moment|minute)|give me a (?:sec|second|moment|minute)|let me (?:think|see|check|read|look)(?: (?:it|this|that))?)(?:[, ]+(?:wait|please|a (?:sec|second|moment|minute)|let me (?:think|see|check|read|look)(?: (?:it|this|that))?))*$", re.I)


SOUNDS = {"except": "accept", "excepted": "accepted", "aloud": "allowed", "know": "no", "yest": "yes", "yess": "yes", "denny": "deny", "denied": "deny", "prove": "approve", "improve": "approve"}  # what a short answer is sometimes heard as


def approval(text):
    """"yes" or "no" when the whole sentence says nothing else, "weak" for a yes that people say all the time, None when it needs a closer look."""
    words = re.sub(r"[^\w' -]+", " ", text.replace("’", "'")).lower().split()
    words = [SOUNDS.get(w, w) for w in words] if len(words) < 4 else words
    found, i = [], 0
    if not words or len(words) > 14:
        return None
    while i < len(words):
        for n in range(min(8, len(words) - i), 0, -1):
            part = " ".join(words[i:i + n])
            kind = "no" if REFUSAL.match(part) else "weak" if WEAK.match(part) else "yes" if AGREES.match(part) else "" if PADDING.match(part) else None
            if kind is not None:
                break
        else:
            return None
        found, i = found + [kind], i + n
    said = {k for k in found if k}
    return "yes" if said == {"yes", "weak"} else said.pop() if len(said) == 1 else None


YES = re.compile(r"^(?:yes|yeah|yep|sure|okay|ok)?[, ]*(?:allow(?: it| that)?|do it|go ahead|approve(?: it)?|yes please)$", re.I)
SHORT_YES = re.compile(r"^(?:yes|yeah|yep|sure|okay|ok|please)$", re.I)
NO = re.compile(r"^(?:no|nope|don't|do not|cancel|stop|deny|never ?mind|no thanks|don't do (?:it|that))$", re.I)
DANGLING = re.compile(r"(?:\b(?:and|then|to|the|thee|a|an|on|in|for|with|of|my|called|named|or|but|from|into|about|says?|saying|(?<!it )(?<!that )is|also|my|your|some|titled|at|by|than|between|because|if|every|they|we)|,)$", re.I)

# Changes what is already under way, so it interrupts. Anything else said during a task is the next step and waits its turn.
FIX = re.compile(r"^(?:(?:oh|uh|um|and|but|okay|hey)[, ]+)*(?:no|nope|not|wait|stop|actually|instead|rather|i mean|i meant|sorry|scratch that|strike that|forget (?:it|that|what)|on second thought|never ?mind|cancel|don't|do not|"
                 r"wrong|that's (?:not|wrong)|undo)\b", re.I)
FIX_COMING = re.compile(r"\b(?:no|nope|wait|stop|actually|instead|i mean|i meant|sorry|scratch that|strike that|never ?mind|forget (?:it|that|what|i)|take (?:that|it) back|hold on|on second thought|oops|cancel|don't|do not)\b", re.I)
LEAD = {"and", "so", "but", "then", "also", "next", "finally", "lastly", "first", "second", "third", "afterwards", "please"}
TAKING_BACK = {"um", "uh", "no", "nope", "wait", "actually", "sorry", "mean", "meant", "mind", "instead", "just", "don't", "not"}
STEP = r"(?:leave|keep|change|remove|replace|choose|pick|use|let's|ask|call|" + VERB[3:]
WAITS = re.compile(r"^(?:(?:and|then|but|so)\s+)*(?:if|when|once|before|after|unless|until|while|as soon as|don't|do not|never)\b", re.I)


ASKS = re.compile(r"^(?:(?:and|so|okay|ok|now|wait)[, ]+)*(?:(?:what|which|where|when|who|how|does|do|did|can|could|has|have)\b(?:\W+\w+){2}|(?:is|are) (?:it|this|that|the|there|my|any)\b)", re.I)  # a question, to Dive or to someone in the room


def step_end(words, start, pause):
    """While someone is still talking: where the last finished step ends, or 0.

    A step is finished once the next one has begun: "put Anna in the name field | then turn on the ...".
    pause is the number of words there were at the last short pause.
    """
    low, end = [w.lower().strip(",.;:!?") for w in words], 0
    for i in range(start + 2, len(words)):
        j = i
        while j < len(low) and (low[j] in LEAD or low[j:j + 2] == ["after", "that"] or (j > i and low[j - 1:j + 1] == ["after", "that"])):
            j += 1
        if j + 1 >= len(low) or low[i - 1] in LEAD or low[i - 1] in TAKING_BACK or not (j > i or i == pause or words[i - 1][-1] in ",.;:"):
            continue
        part = " ".join(words[start:i]).strip(" ,.;:")
        if TOOK_BACK.search(part):
            continue
        if re.match(STEP, " ".join(low[j:])) and re.search(r"\b" + STEP, part, re.I) and not DANGLING.search(part) and not WAITS.match(part):
            end = i
    if end:
        from repair import mend
        if mend(" ".join(words[start:])).how != "none":  # they are correcting themselves: nothing starts before the sentence is over
            return 0
    return end


TOOK_BACK = re.compile(r"\b(?:hold on|hang on|hold up|second thoughts?|oops|whoops|my bad|my mistake|(?:scratch|strike|cancel|forget|ignore|not) (?:that|it|this)|(?:never|scratch|strike|forget|i take|take that|change[d]? my))$", re.I)


def instructs(text):
    """Starts with an instruction, rather than background such as "I'm filling in a form"."""
    low = text.lower().replace(",", " ").split()
    while low and low[0] in LEAD:
        low.pop(0)
    return bool(re.match(STEP, " ".join(low)))


def interrupts(text, command):
    """Does this change what is under way? "But don't save it" does not, when saving was never mentioned: that can wait its turn."""
    if not FIX.match(text):
        return False
    ban = re.match(r"(?:(?:and|but|oh)[, ]+)*(?:don't|do not) (\w+)", text, re.I)
    return not ban or ban[1].lower() in command.lower() or ban[1].lower() in ("do", "touch", "bother")


def clean(text):
    return re.sub(r"\s+", " ", text).strip(" ,.!?")


def hailed(text):
    """(how sure it is that Dive was called: 0, 1 or 2, the rest). 1 is an everyday word used as a name, followed by words that do not sound like a request."""
    text = text.strip()
    hits = [(a, b, sure) for a, b, sure in wake.calls(text) if sure is not None or requests(text[b:]) and not re.match(r"\W*(?:when|where|who|why)\b", text[b:], re.I)]
    if not hits:
        if (set_apart := wake.aside(text)) and (fits(set_apart[0]) if set_apart[1] else requests(set_apart[0]) and not FREE.match(set_apart[0]) and not loose(clean(set_apart[0]))):
            return 2, clean(set_apart[0])
        return 0, clean(text)
    a, b, sure = hits[-1]
    rest, first = clean(text[b:]), hits[0]
    if not rest or len(hits) > 1 and not fits(rest):  # "open Notepad, hey Dive", or "write hey Dive in the box"
        before = clean(text[first[1]:a] if len(hits) > 1 else text[:a])
        if len(hits) > 1 and rest:
            sure, rest = first[2], clean(text[first[1]:])
        elif len(hits) > 1 or requests(before):
            rest = before
    elif len(hits) > 1:  # they called twice. Mostly that is a new start: "hey Dive open, hey Dive open Notepad"
        before = clean(text[hits[-2][1]:a])
        if requests(before) and not loose(before) and before.split()[0].lower() != rest.split()[0].lower():
            rest = f"{before}, {rest}"
    return (2 if sure or not rest or fits(rest) else 1), rest


def fits(rest):
    """Do these words sound as if they were said to Dive?"""
    return any(p.match(rest) for p in (COMMAND, ASKS, PLAINLY, STOP, CHANGE, SHORT_YES, YES, NO))


def requests(rest):
    """Starts like a request or a question to an assistant on a PC, whoever is meant."""
    rest = rest.strip(" ,.!?")
    return len(rest.split()) >= 2 and bool(COMMAND.match(rest) or QUESTION.match(rest)) and not PEOPLE.search(rest) and not BY_HAND.search(rest)


FREE = re.compile(r"^(?:please |can you |could you )*(?:search|find|look up|google|play|write|type|send|reply|text|message|email|tell|say|research|translate)\b", re.I)  # ends in words of their own choice: "play deep dive"


def strip_wake(text):
    """Returns (was Dive named, the rest)."""
    sure, rest = hailed(text)
    return sure > 0, rest


def someone_else(text):
    """"Hey Josh, open your Discord real quick": a request, with the name of somebody who is not Dive."""
    m = NAMED_OTHER.match(text)
    return bool(m and m[1].lower() not in NOT_A_NAME and not COMMAND.match(text.split(" ", 1)[1]) and COMMAND.match(m[2]) and not any(wake.like(m[1], p.name) >= .6 for p in wake.phrases()))


def decide(text, *, mode="wake", forced=False, running=False, asking=False, window=False, question=False):
    """What to do with something heard: (kind, command).

    kind is wake, command, stop, no or ignore. While Dive asks to allow something: yes, weak (a yes that may be for someone else), no, later (they want time) or reply (anything else).
    mode     wake: needs the name.  open: anything that starts like a command counts.  key: only while the key is held.
    forced   the talk key was held, so it was certainly meant for Dive
    running  a task is in progress          asking   Dive is waiting for a yes
    window   Dive finished a moment ago     question Dive's last message asked something
    """
    named, rest = strip_wake(text)
    sure = named or forced
    if not rest:
        return ("wake", "") if named else ("ignore", "")
    if asking:
        if said := approval(rest):
            return said, rest
        if THINKING.match(rest):
            return "later", rest
        return ("no", rest) if STOP.match(rest) else ("reply", rest)  # reply: a change, a question, or not for Dive at all. See judge.ALLOWED
    if running and (STOP.match(rest) or _takes_back(rest) and not re.search(r"\blast\b", rest, re.I)):
        return "stop", rest
    if not sure and someone_else(rest):
        return "ignore", rest  # "Hey Josh, open your Discord real quick"
    if window and question and approval(rest) == "no":
        return "no", rest  # "Want me to try again?" "Nah."
    if sure and not running and not window and CALLS_OFF.search(rest) and _takes_back(rest):
        return "no", rest  # nothing is under way or just done that "never mind" could mean
    if sure:
        return "command", rest
    if mode == "key":
        return "ignore", rest
    if running or asking or window:
        if CHANGE.match(rest) or COMMAND.match(rest) or ADDS.match(rest) or ASKS.match(rest):
            return "command", rest
        if window and question and len(rest.split()) <= 25:
            return "command", rest
    if mode == "open" and requests(rest):  # only a candidate: core asks the judge who it is for
        return "command", rest
    return "ignore", rest


CALLS_OFF = re.compile(r"never ?mind|forget|chang\w+ my mind|start (?:over|again)|^(?:\W|no|wait|actually|oh|hold on|hang on)+$", re.I)


def _takes_back(rest):
    from repair import takes_back  # it needs the patterns here
    return takes_back(rest)


NAMED_OTHER = re.compile(r"^(?:hey|yo|hi|oi)[, ]+(\w+)[, ]+(.+)$", re.I | re.S)
NOT_A_NAME = {"there", "um", "uh", "so", "now", "please", "also", "actually", "just", "and", "then", "ok", "okay", "wait", "no", "can", "could", "would", "will", "you", "it", "that", "this", "the", "i"}

OPENER = re.compile(r"^(?:no|nope|not that|actually|wait|instead|sorry|oh|okay|ok|so|well|um|uh|please|i mean|i meant|hey)$", re.I)

LONE_VERB = re.compile(r"^(?:please )?(?:put|open|close|search|find|look up|go|click|type|write|press|hit|select|switch|show|turn|start|launch|send|reply|delete|move|"
                       r"rename|create|make|add|set|check|read|tell me|fill|put|enter|download|answer)$", re.I)


AND_VERB = re.compile(r"\b(?:and|then) (?:put|open|search|find|look up|go to|type|write|select|switch|set|send|move|rename|create|make|add|enter|draw|tell|text)$", re.I)  # "open Notepad and write"
PHRASAL = re.compile(r"\b(?:turn|switch|log|sign|zoom|carry|keep|move|put|hold|hang|get|come|bring|hop|plug)\b.*\b(?:on|in)$", re.I)
SUBJECT = re.compile(r"^(?:(?:and|so|but|then|oh|okay|well)[, ]+)*(?:i|you|he|she|it|we|they|there|this|that)(?:'\w+| have| am| is| was| want| need| will| can| think| just)?$", re.I)


def dangles(rest):
    """Ends on a word that needs another one. Questions may end that way: "what does it say", "what is this for"."""
    return bool(DANGLING.search(rest)) and not PHRASAL.search(rest) and not (ASKS.match(rest) and not re.search(r"\b(?:and then|and|the|a|an|or|but|my|your|some)$|,$", rest, re.I))


def unfinished(text):
    """A loose end: words that say nothing without the ones that follow, such as "and", "open the" or "I have"."""
    return loose(strip_wake(text)[1])


def loose(rest):
    return bool(OPENER.match(rest) or LONE_VERB.match(rest) or AND_VERB.search(rest) or SUBJECT.match(rest) or rest.lower() in LEAD or dangles(rest))


CORRECTING = re.compile(r"\w\W+(?:actually|no|wait|hold on|hang on|i mean|i meant|(?:or|but) rather|or actually|on second thoughts?|oops|whoops|my bad|let me start (?:over|again)|make that)[\s,.…]*$", re.I)  # the right words come next
OVER = re.compile(r"[.?!]\W*$")
HUMMING = re.compile(r"(?:^|[\s,])(?:um+|uh+|uhm|er+|erm|hmm*|mm+|like|you know)[\s,.]*$", re.I)  # looking for the next word


def silence_needed(text, done=None):
    """Seconds of quiet that end a sentence. Longer when it clearly is not finished, as in "No, ... the other one".

    done: how finished the voice sounded, 0 to 1, see turn.py. Words that need another one count more than the voice."""
    rest = strip_wake(text)[1]
    if not text or not rest:
        return 1.2
    if CORRECTING.search(rest) and not QUESTION.match(rest) or HUMMING.search(rest) or loose(rest):
        return 1.8 if done is not None and (done < .5 or HUMMING.search(rest) or dangles(rest)) else 1.2
    if done is None or .15 <= done < .85:
        return .65
    return 1.4 if done < .15 else .9 if text.rstrip().endswith(",") else .35 if OVER.search(text) else .65  # the careful models set a full stop where a sentence sounds over
