"""How fast each Claude model answers through the real program, with and without fast mode. claude_speed.py model [fast] [effort]"""
import json, os, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import agent
model, fast, effort = sys.argv[1], "fast" in sys.argv, next((a for a in sys.argv if a in ("low", "medium", "high")), "low")
env = {k: v for k, v in os.environ.items() if not k.startswith("CLAUDE")}; env["MAX_THINKING_TOKENS"] = "0"
t = time.time(); p = subprocess.Popen([agent.claude_exe(), "-p", "--model", model, "--effort", effort, "--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages", "--verbose", "--tools", "", "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence", "--system-prompt", agent.SYSTEM] + (["--settings", '{"fastMode": true}'] if fast else []), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace", env=env, creationflags=0x08000000)
firsts, wholes, seen = [], [], set()
Q = ["Connection check. Reply with done.", "Command: open the calculator and work out 12 times 9", "Command: go to wikipedia and look up red pandas", "Command: write a two line poem about rain on a new page in notepad", "Command: what can you do for me"]
for i, q in enumerate(Q):
    a = time.time(); first = None; text = ""
    p.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": q + ("" if not i else "\nActive window: 'Notes - Notepad'\nOpen windows: []\nNo screenshot this time.\nControls:\n0 edit 'Text editor' 300,300 focused")}]}}) + "\n"); p.stdin.flush()
    for line in p.stdout:
        try: d = json.loads(line)
        except ValueError: print("??", line[:200]); continue
        for k, v in d.items():
            if "fast" in k and (k, str(v)) not in seen: seen.add((k, str(v))); print("   ", d["type"], d.get("subtype"), k, v)
        if d["type"] == "system" and d.get("subtype") not in ("init", "status") and (s := json.dumps(d)[:260]) not in seen: seen.add(s); print("   ", s)
        if d["type"] == "stream_event" and (d["event"].get("delta") or {}).get("type") == "text_delta": first = first or time.time(); text += d["event"]["delta"]["text"]
        if d["type"] == "result":
            u = d.get("usage") or {}; print(f"{(first or time.time()) - a:.2f} first {time.time() - a:.2f} whole | speed {u.get('speed')} | ${d.get('total_cost_usd', 0):.4f} | {d.get('is_error') and d.get('result') or ''}", " ".join(text.split())[:150]); break
    if i and first: firsts.append(first - a); wholes.append(time.time() - a)
print(model, "fast" if fast else "", effort, "first word", round(sorted(firsts)[len(firsts) // 2], 2) if firsts else None, "whole", round(sorted(wholes)[len(wholes) // 2], 2) if wholes else None, f"| ready in {time.time() - t - sum(wholes):.1f}")
subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], capture_output=True)
