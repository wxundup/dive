"""How long one look of reflex.py takes on the films of the tests. The same in Rust: cargo run --release -p dive-reflex --example speed"""
import bz2, json, os, struct, time
import numpy as np
import reflex_films as f
if __name__ == "__main__":
    at = os.path.join(f.HERE, "..", "..", "crates", "reflex", "tests", "golden", "films")
    for game in json.load(open(os.path.join(at, "films.json"), encoding="utf-8")):
        raw, shots, i, last = bz2.decompress(open(os.path.join(at, game["name"] + ".bz2"), "rb").read()), [], 0, np.zeros((0, 0, 3), np.uint8)
        while len(shots) < game["frames"]:
            *a, l, t, r, b = struct.unpack_from("<8h", raw, i); i += 16; size = (a[3] - a[1], a[2] - a[0], 3); last = last.copy() if last.shape == size else np.zeros(size, np.uint8)
            n = (b - t) * (r - l) * 3; last[t:b, l:r] = np.frombuffer(raw, np.uint8, n, i).reshape(b - t, r - l, 3); i += n; shots.append(last)
        best, run = 9e9, game["runs"][0]
        for _ in range(3):
            k = [0]
            def grab(area): f.clock.t += .02; k[0] += 1; return shots[k[0] - 1]
            t = time.perf_counter(); f.run(grab, None, run["code"], game["box"], run["secs"], None); best = min(best, (time.perf_counter() - t) / k[0])
        print(f"{game['name']:8} {best * 1e3:7.3f} ms a look, {1 / best:6.0f} a second", flush=True)
