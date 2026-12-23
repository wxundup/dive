"""Which decision model on OpenRouter is quick and right about invented sentences? decide_speed.py id [n]"""
import http.client, json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import keystore
KEY = keystore.load(); model = sys.argv[1]
c = http.client.HTTPSConnection("openrouter.ai", timeout=15)
def ask(state, questions, deny=True):
    global c
    body = {"model": model, "state": state, "questions": questions}
    if deny: body["provider"] = {"data_collection": "deny"}
    for go in range(2):
        try:
            c.request("POST", "/api/v1/decisions", json.dumps(body), {"Authorization": "Bearer " + KEY, "Content-Type": "application/json"}); r = c.getresponse(); return r.status, json.loads(r.read() or b"{}"), dict(r.getheaders())
        except (http.client.HTTPException, OSError): c = http.client.HTTPSConnection("openrouter.ai", timeout=15)
Q = {"dive": {"type": "noul", "instructions": "Are the newest words an instruction or question for the voice assistant on the PC, rather than for a person in the room or on a call?"},
     "level": {"type": "choice", "instructions": "How hard is the request for an assistant that operates the PC?", "criteria": {"quick": "one or a few obvious steps: open, click, type, search, play, a plain fact", "careful": "several dependent steps, judgment, or writing that has to be good", "deep": "long work: analysis, planning, research, code or a document"}}}
S = [("open the calculator", True, "quick"), ("dude did you see the game last night", False, None), ("go through my downloads folder and work out which files are duplicates and write me a plan to clean it up", True, "deep"), ("can you pass me the salt", False, None), ("turn it down a bit", True, "quick"), ("reply to Mira that friday works but ask her politely to move it an hour later", True, "careful")]
if __name__ == "__main__":
    took = []
    for i, (w, d, l) in enumerate(S):
        a = time.time(); st, r, h = ask({"newest_words": w, "last_request": "open the chat with Mira", "window_in_front": "Mira - Discord"}, Q); took.append(time.time() - a)
        if st != 200: print(st, json.dumps(r)[:400], {k: v for k, v in h.items() if "limit" in k.lower() or "retry" in k.lower()}); break
        A = r["answers"]; print(f"{took[-1]:.2f}s", w[:50], "| dive", A["dive"].get("noul"), "want", d, "|", A["level"].get("choice"), "want", l, "|", r.get("provider"), r.get("usage", {}).get("cost"), r.get("usage", {}).get("input_tokens"))
    print(model, "median", round(sorted(took[1:] or took)[len(took[1:] or took) // 2], 2))
