"""The hot paths of the desk in Python and in Rust, taking turns so that a busy PC hits both. desk_bench.py DESK.exe [look|rest|slow]
The screen is only grabbed into memory and forgotten: no picture of it is kept or shown. Clicks and keys go to a pretend mouse and keyboard."""
import ctypes, json, os, queue, statistics as st, subprocess, sys, tempfile, time
root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(root), "dive")); ctypes.windll.shcore.SetProcessDpiAwareness(2)
import commands, hands, screen, sight, win32gui
from PIL import Image, ImageDraw, ImageFont
rust = subprocess.Popen([sys.argv[1], "bench"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
part = sys.argv[2]
eyes, mon = screen.Eyes(), screen.screens()[0]


def ask(line):
    rust.stdin.write(line + "\n"); rust.stdin.flush()
    return json.loads(rust.stdout.readline())


def both(name, py, line, n=15):
    a, b, one, two = [], [], None, None
    py(); ask(line)  # the first is slower for both
    for _ in range(n):
        t = time.perf_counter(); one = py(); a.append((time.perf_counter() - t) * 1000)
        ms, two = ask(line); b.append(ms)
    print(f"{name:22} Python {st.median(a):8.2f} (best {min(a):7.2f})   Rust {st.median(b):8.2f} (best {min(b):7.2f}) ms", flush=True)
    return one, two


def read(h, area):
    r = queue.Queue(); eyes._jobs.put((h, area, r)); return r


if part == "look":
    for kind, many in (("qt", 50), ("web", 50), ("qt", 800), ("web", 800)):
        p = subprocess.Popen([sys.executable, os.path.join(root, "tests/golden/desk_host.py"), kind, str(many)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True); h = int(p.stdout.readline())
        area = win32gui.GetWindowRect(h)
        for _ in range(40):  # a web page builds its controls only once somebody asks
            if len(ask(f"read|{h}")[1]) > 20 and len(read(h, area).get()) > 20:
                break
            time.sleep(.2)
        one, two = both(f"controls {kind} {many}", lambda: read(h, area).get(), f"read|{h}", 8 if many > 100 else 15)
        one = [[e[0], e[1], list(e[2:6]), e[6]] for e in one]
        print(f"  {len(one)} and {len(two)} controls, {'the same' if one == two else 'DIFFERENT: ' + str([(x, y) for x, y in zip(one, two) if x != y][:4])}")
        def look():
            r = read(h, mon); screen.grab(mon); r.get()
        both(f"look {kind} {many}", look, f"look|{h}", 8 if many > 100 else 15)
        p.stdin.close(); p.wait()
if part == "rest":
    both("grab", lambda: screen.grab(mon) and None, "grab", 25)
    both("settle", lambda: eyes.settle(lambda: None), "settle", 12)
    page = Image.new("RGB", (2560, 1440), "white"); d = ImageDraw.Draw(page); f = ImageFont.truetype("segoeui.ttf", 24)
    for i in range(38):
        d.text((40, 20 + i * 37), f"Row {i} of the invented page: settings, accounts and savings, {i * 731} items in the green folder", fill=(20, 20, 20), font=f); d.text((1500, 20 + i * 37), f"Open Close Rename {i}", fill=(0, 60, 160), font=f)
    raw = os.path.join(tempfile.gettempdir(), f"dive_page_{os.getpid()}.raw")
    try:
        open(raw, "wb").write(page.tobytes()); ask(f"load|{raw}|2560|1440")
    finally:
        os.remove(raw)
    one, two = both("words 2560x1440", lambda: sight.read(page), "ocr", 8)
    words = lambda lines: [[list(w) for w in line] for line in lines]
    print(f"  {sum(map(len, one))} words, {'the same' if words(one) == words(two) else 'DIFFERENT'}")
    def picture():
        screen.View("", (1, 1), (0, 0), 1, "", 0, shot=page).picture()
    both("picture for the model", picture, "picture|1568", 10)
    from types import SimpleNamespace as N
    at = [0, 0]; h = hands.Hands.__new__(hands.Hands); h.stop, h.held_until, h.own_escape = hands.threading.Event(), 0.0, 0.0
    hands.win32api = N(GetCursorPos=lambda: tuple(at), SetCursorPos=lambda p: at.__setitem__(slice(None), p))
    def send(n, items, size):
        m = items[0]._obj if hasattr(items[0], "_obj") else items[0]
        if m.type == 0 and m.u.mi.flags & 1: at[:] = int(m.u.mi.dx * 2560 / 65536), int(m.u.mi.dy * 1440 / 65536)
        return n
    hands.u32 = N(GetAsyncKeyState=lambda k: 0, SendInput=send, MapVirtualKeyW=lambda a, b: 0, GetSystemMetrics=lambda n: {76: 0, 77: 0, 78: 2560, 79: 1440}[n]); h.begin()
    both("click", lambda: h.click(50, 50), "click", 30)
    both("type 520 letters", lambda: h.type("Hello there. " * 40), "type")
    both("drag 1000 pixels", lambda: h.drag([(100, 100), (900, 700)]), "drag", 6)
if part == "slow":
    print("script says", *both("script", lambda: commands.run_script("'hi'", {}, lambda: None), "script", 6))
    def stop():
        t = time.time()
        def check():
            if time.time() - t > .7: raise hands.Stopped()
        try: commands.run_script("Start-Sleep 20", {}, check)
        except hands.Stopped: pass
    both("stop after 700 ms", stop, "stop", 4)
    def apps():
        h = hands.Hands.__new__(hands.Hands); h._load_apps(); return h.apps
    one, two = both("list of apps", apps, "apps", 4)
    print(f"  {len(one)} and {len(two)} apps, {'the same' if one == {a.lower(): b for a, b in two} else str(sum(1 for a, b in two if one.get(a.lower()) != b)) + ' DIFFERENT'}")  # numbers only: what is installed is nobody's business
rust.stdin.close(); rust.wait()
