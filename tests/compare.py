"""Runs everyday.py in parts at the same time and adds them up. compare.py [folder of another version] [parts] [times]"""
import json, os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__)); where = next((a for a in sys.argv[1:] if os.path.isdir(a)), None); nums = [int(a) for a in sys.argv[1:] if a.isdigit()]; parts, times = (nums + [4, 1][len(nums):])[:2]
env = {**os.environ, "PYTHONIOENCODING": "utf-8", **({"DIVE": os.path.abspath(where)} if where else {})}
ps = [subprocess.Popen([sys.executable, os.path.join(HERE, "everyday.py"), str(times), f"part={i + 1}/{parts}"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env, encoding="utf-8", errors="replace") for i in range(parts)]
rows, bad = [], []
for i, p in enumerate(ps):
    out = p.communicate()[0]; line = next((x for x in out.splitlines() if x.startswith('{"ok"')), None)
    if not line: print("part", i + 1, "broke:", out[-800:]); continue
    d = json.loads(line); rows += d["rows"]; bad += d["bad"]; print("\n".join(x[:420] for x in out.splitlines() if x[:4] in ("PASS", "FAIL", "    ") and not x.startswith('{')))
med = lambda v: sorted(v)[len(v) // 2]
print(f"\n{where or 'this version'}: {len(rows) - len(bad)}/{len(rows)} right | first action median {med([r[1] for r in rows]):.2f} s | finished median {med([r[2] for r in rows]):.2f} s, slowest {max(r[2] for r in rows):.1f} s, all {sum(r[2] for r in rows):.1f} s | replies {sum(r[3] for r in rows)} | wrong: {bad}")
