"""The Python and the Rust controls server on the same practice window, on a desktop nobody sees. Prints where they differ and how long each took.
desk_live.py PRACTICE.exe DESK.exe: the first is the test program of crates/desk/tests/desktop.rs, the second its example."""
import json, os, subprocess, sys, time
import win32api, win32con, win32event, win32file, win32pipe, win32process, win32security, win32service
root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
dive = os.path.join(os.path.dirname(root), "dive")
place = f"dive-live-{os.getpid()}"
desktop = win32service.CreateDesktop(place, 0, win32con.MAXIMUM_ALLOWED, None)

class There:
    """A program on that desktop, with its input and output as lines."""
    def __init__(self, line, **env):
        sa = win32security.SECURITY_ATTRIBUTES(); sa.bInheritHandle = True
        inside, self.to = win32pipe.CreatePipe(sa, 0)
        self.back, out = win32pipe.CreatePipe(sa, 0)
        for h in (self.to, self.back):
            win32api.SetHandleInformation(h, win32con.HANDLE_FLAG_INHERIT, 0)
        si = win32process.STARTUPINFO()
        si.lpDesktop, si.dwFlags, si.hStdInput, si.hStdOutput, si.hStdError = "WinSta0\\" + place, win32con.STARTF_USESTDHANDLES, inside, out, win32file.CreateFile("NUL", win32con.GENERIC_WRITE, 3, sa, win32con.OPEN_EXISTING, 0, None)
        self.p = win32process.CreateProcess(None, line, None, None, True, win32con.CREATE_NO_WINDOW, {**os.environ, **env}, dive, si)[0]
        inside.close(); out.close(); self.rest = b""
    def line(self):
        while b"\n" not in self.rest:
            self.rest += win32file.ReadFile(self.back, 65536)[1]
        one, self.rest = self.rest.split(b"\n", 1)
        return one.decode("utf-8")
    def ask(self, **message):
        win32file.WriteFile(self.to, (json.dumps(message) + "\n").encode())
        return self.line()
    def end(self):
        self.to.close()
        if win32event.WaitForSingleObject(self.p, 3000):
            win32process.TerminateProcess(self.p, 1)

def session(server):
    window = There(f'"{sys.argv[1]}" --exact practice --ignored --nocapture', DIVE_OUT="NUL")
    try:
        while not window.line().startswith("window "):
            pass
        t = time.perf_counter()
        s = There(server)
        T, said = "Dive practice – Übung", []
        try:
            said.append(("initialize", 0, s.ask(jsonrpc="2.0", id=1, method="initialize", params={"protocolVersion": "2024-11-05"})))
            first = time.perf_counter() - t
            said.append(("tools/list", 0, s.ask(jsonrpc="2.0", id="b", method="tools/list")))
            for tool, args in [("list_windows", {}), ("read_window", {"title": "dive"}), ("read_window", {"title": T}), ("read_window", {"title": "zzz"}), ("press", {"window": T, "control": 'button "Press me"'}), ("press", {"window": T, "control": 'button "Off"'}), ("press", {"window": T, "control": "Same"}), ("press", {"window": T}),
                    ("press", {"window": T, "control": 'checkbox "Tick"'}), ("press", {"window": T, "control": 'radio "One"'}), ("press", {"window": T, "control": 'text "Plain words"'}), ("read_window", {"title": T}), ("fill", {"window": T, "control": 'edit ""', "text": "x"}), ("fill", {"window": T, "control": 'edit ""', "text": "Größe 😀 \"q\"", "replace": True}),
                    ("fill", {"window": T, "control": 'edit "" #2', "text": "x", "replace": True}), ("fill", {"window": T, "control": 'button "Same" #2', "text": "x"}), ("choose", {"window": T, "control": 'combobox ""', "option": "green"}), ("read_window", {"title": T}), ("choose", {"window": T, "control": 'combobox ""', "option": "Pink"}), ("read_window", {"title": T}), ("nothing", {})]:
                t = time.perf_counter()
                r = s.ask(jsonrpc="2.0", id=2, method="tools/call", params={"name": tool, "arguments": args})
                said.append((f"{tool} {args}", time.perf_counter() - t, r))
        finally:
            s.end()
        return first, said
    finally:
        window.end()

(a, py), (b, rs) = session(f'"{sys.executable}" quiet_tools.py'), session(f'"{sys.argv[2]}" serve')
print(f"until the first answer: {a * 1000:.0f} ms, {b * 1000:.0f} ms")
for (what, t, one), (_, t2, two) in zip(py, rs):
    print(f"{t * 1000:7.1f} {t2 * 1000:7.1f} ms  {'same' if json.loads(one) == json.loads(two) else 'DIFFERENT'}  {what[:90]}")
    if json.loads(one) != json.loads(two):
        print("   ", one[:3000]); print("   ", two[:3000])
