"""Commands Dive makes for itself: saved steps, and small PowerShell scripts for what a mouse cannot do.

A script runs as the user, not in a sandbox. So the user sees the exact text and says yes before it first runs. After any change to the text it asks again.
"""
import hashlib, json, os, re, subprocess, tempfile, threading, time

LIMIT = 120  # seconds a script may run
SHOWN = 1500  # characters of its output the model gets back

# Hides what it does, fetches code to run, gets more rights, weakens protection, reads secrets, or stays behind. Never offered to the user at all.
# This catches honest mistakes and clumsy tricks. The user's yes to the visible text is the real safeguard.
REFUSED = re.compile(r"\biex\b|invoke-expression|encodedcommand|\s-e(?:nc|c)?\s|frombase64|downloadstring|downloadfile|\brunas\b|mppreference|set-executionpolicy|\bnetsh\b|bcdedit|vssadmin|"
                     r"diskpart|format-volume|clear-disk|initialize-disk|login data|\.ssh\b|cmdkey|get-credential|credentialmanager|passwordvault|scheduledtask|schtasks|currentversion\\run|"
                     r"new-service|set-service|\bmshta\b|rundll32|regsvr32|certutil|bitsadmin|\b(?:powershell|pwsh|cmd|wscript|cscript)(?:\.exe)?\b|scriptblock\]?::create|invoke-command", re.I)
# Hard to take back: asked every time, also when the same script was allowed before.
ALWAYS_ASK = re.compile(r"remove-item|\b(?:ri|rm|del|erase|rd|rmdir)\b|::delete|\.delete\(|tobin|stop-process|\bkill\b|taskkill|stop-computer|restart-computer|shutdown|logoff|registry|hk(?:cu|lm):|"
                        r"set-itemproperty|invoke-webrequest|invoke-restmethod|\b(?:iwr|irm|curl|wget)\b|webclient|httpclient|send-mailmessage|clear-content|clear-recyclebin|uninstall", re.I)

PRELUDE = r"""$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8
$a = $env:DIVE_INPUT | ConvertFrom-Json
$Desktop=[Environment]::GetFolderPath('Desktop'); $Documents=[Environment]::GetFolderPath('MyDocuments'); $Pictures=[Environment]::GetFolderPath('MyPictures'); $Videos=[Environment]::GetFolderPath('MyVideos'); $Music=[Environment]::GetFolderPath('MyMusic')
$Downloads=(New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path
function ToBin($path) { Add-Type -AssemblyName Microsoft.VisualBasic; foreach ($p in $path) { $f = (Get-Item -LiteralPath $p); if ($f.PSIsContainer) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($f.FullName,'OnlyErrorDialogs','SendToRecycleBin') } else { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($f.FullName,'OnlyErrorDialogs','SendToRecycleBin') } } }
foreach ($DiveIn in $a.PSObject.Properties) { if (-not (Test-Path -LiteralPath "variable:$($DiveIn.Name)")) { Set-Variable -Name $DiveIn.Name -Value $DiveIn.Value } }  # a model may write $folder for $a.folder
"""


def words(text):
    return " ".join(re.sub(r"[^\w\s{}]+", " ", str(text)).lower().split())


def mark(script):
    return hashlib.sha256(script.encode()).hexdigest()


def fill(value, given):
    """Puts the inputs where {name} stands, in every text of a saved step."""
    if isinstance(value, str):
        return re.sub(r"\{(\w+)\}", lambda m: str(given.get(m[1], m[0])), value)
    if isinstance(value, list):
        return [fill(v, given) for v in value]
    return {k: fill(v, given) for k, v in value.items()} if isinstance(value, dict) else value


class Commands:
    def __init__(self, folder):
        self.path, self.lock, self.on_change = os.path.join(folder, "data", "commands.json"), threading.Lock(), lambda: None
        try:
            with open(self.path, encoding="utf-8") as f:
                self.all = json.load(f)
        except (OSError, ValueError):
            self.all = {}

    def _write(self):
        os.makedirs(os.path.dirname(self.path), exist_ok=True)
        with open(self.path + ".new", "w", encoding="utf-8") as f:
            json.dump(self.all, f, indent=1, ensure_ascii=False)
        os.replace(self.path + ".new", self.path)
        self.on_change()

    def get(self, name):
        name = words(name)
        c = next((c for n, c in self.all.items() if words(n) == name), None)
        if not c:
            raise RuntimeError(f"there is no saved command called {name!r}")
        return c

    def save(self, name, about="", say=(), inputs=(), do=None, ps=None):
        name = " ".join(str(name).split())[:40]
        if not words(name) or bool(do) == bool(ps):
            raise ValueError("a command needs a name, and either steps in do or a script in ps")
        with self.lock:
            old = next((n for n in self.all if words(n) == words(name)), None)
            was = self.all.pop(old, {}) if old else {}
            self.all[name] = {"name": name, "about": str(about)[:160], "say": [str(s)[:80] for s in ([say] if isinstance(say, str) else say or [])][:5], "inputs": [str(i) for i in inputs or []][:6],
                              **({"do": do} if do else {"ps": ps}), "allowed": was.get("allowed", []) if was.get("ps") == ps else []}
            self._write()

    def forget(self, name):
        with self.lock:
            if self.all.pop(name, None):
                self._write()

    def listing(self):
        return "; ".join(f"{c['name']}({', '.join(c['inputs'])}): {c['about']}" for c in list(self.all.values())[-30:])

    def match(self, text):
        """A saved command whose name or phrase is exactly what was said, as (name, inputs)."""
        said = words(re.sub(r"^(?:please|can you|could you|run|do|start)\s+(?:the |my )?", "", text.strip(), flags=re.I))
        for c in list(self.all.values()):
            for phrase in [c["name"], *c["say"]]:
                p = words(phrase)
                pattern = re.sub(r"\\\{(\w+)\\\}", r"(?P<\1>.+)", re.escape(p)) if len(re.findall(r"\{\w+\}", p)) == len(set(re.findall(r"\{\w+\}", p))) else None
                m = pattern and (re.fullmatch(pattern, said) or re.fullmatch(pattern, words(text)))
                if m and set(c["inputs"]) <= set(m.groupdict()):
                    return c["name"], m.groupdict()

    # --- scripts -----------------------------------------------------------
    def needs_yes(self, script, given, name=None):
        """Raises when it may never run. Otherwise whether the user has to allow it now."""
        if bad := REFUSED.search(script):
            raise RuntimeError(f"Dive does not run scripts with {bad[0].strip()!r}. Find a plain way without it")
        c = self.all.get(name) if name else None
        places = sorted(str(v) for v in given.values() if re.search(r"[\\/:]", str(v)))  # another folder is another question
        return not c or bool(ALWAYS_ASK.search(script)) or [mark(script), places] not in c.get("allowed", [])

    def allow(self, name, script, given):
        with self.lock:
            if c := self.all.get(name):
                places = sorted(str(v) for v in given.values() if re.search(r"[\\/:]", str(v)))
                c["allowed"] = (c.get("allowed", []) + [[mark(script), places]])[-20:]
                self._write()


def run_script(script, given, check):
    """Runs it without a window. Inputs travel as data, never as part of the script. Returns what it printed."""
    fd, path = tempfile.mkstemp(suffix=".ps1", prefix="dive_")
    with os.fdopen(fd, "w", encoding="utf-8-sig") as f:
        f.write(PRELUDE + script)
    out = []
    p = subprocess.Popen(["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File", path], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         encoding="utf-8", errors="replace", cwd=os.path.expanduser("~"), env={**os.environ, "DIVE_INPUT": json.dumps(given)}, creationflags=0x08000000)

    def drain():  # to the end, or a script that prints much would wait for a reader forever. Only the start is kept
        kept = 0
        while part := p.stdout.read(8192):
            if kept < 200_000:
                out.append(part)
                kept += len(part)
    reader = threading.Thread(target=drain, daemon=True)
    reader.start()
    try:
        end = time.time() + LIMIT
        while p.poll() is None:
            check()
            if time.time() > end:
                raise RuntimeError(f"the script was stopped after {LIMIT} seconds")
            time.sleep(0.02)
        reader.join(2)
        text = "".join(out).strip()
        if p.returncode:
            raise RuntimeError("the script failed: " + re.sub(r"\s+", " ", text.replace(path, "script"))[:600])
        return text[:SHOWN]
    finally:
        if p.poll() is None:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], capture_output=True, creationflags=0x08000000)
        try:
            os.remove(path)
        except OSError:
            pass
