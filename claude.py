"""Claude through the installed, unmodified Claude Code program, with the user's own sign-in. It gets no tools and writes text.

Three sizes: Haiku for quick things, Sonnet for what needs care, Opus for what needs thought. Each conversation is a program of its own that stays warm.
"""
import json, os, queue, re, shutil, subprocess, threading, time

import cloud

# fast: may be asked for fast mode. Haiku has none.
TIERS = {
    "haiku": {"label": "Claude Haiku 5.5", "id": "claude-haiku-5-5", "effort": "low", "fast": False},
    "sonnet": {"label": "Claude Sonnet 5.6", "id": "claude-sonnet-5-6", "effort": "low", "fast": True},
    "opus": {"label": "Claude Opus 5.6", "id": "claude-opus-5-6", "effort": "low", "fast": True},
}
REPLY_TIMEOUT = 25


def claude_exe():
    """The real program. npm's claude.cmd wrapper cuts arguments at the first line break, which loses the instructions."""
    exe, shim = shutil.which("claude.exe"), shutil.which("claude.cmd")
    if not exe and shim:
        exe = os.path.join(os.path.dirname(shim), "node_modules", "@anthropic-ai", "claude-code", "bin", "claude.exe")
    if not exe or not os.path.exists(exe):
        raise RuntimeError("Claude Code is not installed")
    return exe


# --- fast mode ---------------------------------------------------------------
# It is billed to usage credits, not to the plan. When it cannot start, Claude Code answers at normal speed, so no task ever depends on it.
WHY_NOT = [  # the reason codes are not documented, so these go by the words in them. The first that fits counts
    (r"extra_usage|usage_credits_(?:off|disabled)|overage_disabled", "Usage credits are turned off in your Claude account, so fast mode can't start"),
    (r"out_of|credits?|limit(?!ed)", "Your Claude usage credits are used up, so fast mode can't start"),
    (r"free|paid|subscription|evaluation|plan", "Your Claude plan doesn't include fast mode"),
    (r"network|connect", "Claude Code couldn't check fast mode, because it had no connection"),
    (r"model", "{} can't be used in fast mode here, so it runs at normal speed"),
    (r"first_party|provider", "Fast mode only works when Claude Code is signed in to Anthropic"),
    (r"org|preference|admin|managed", "Your organization has switched fast mode off"),
    (r"env", "Fast mode is switched off in this PC's environment variables"),
    (r"pending", "Claude Code is still checking whether you can use fast mode"),
]
_slow = None  # why it is not fast, as the last answer in fast mode told
on_fast = lambda: None  # called when that changes, so that Settings can show it. Set by Core


def fast_problem():
    """Why fast mode is off, in a short sentence for Settings. None when it works, or when no program was asked for it yet."""
    return _slow


def _fast_news(tier, state=None, reason=None, speed=None):
    """What a program said about fast mode with an answer. Before the first one it does not know yet."""
    global _slow
    label = TIERS[tier]["label"]
    if speed == "fast":
        why = None
    elif reason:
        why = next((text.format(label) for words, text in WHY_NOT if re.search(words, reason)), f"Claude Code can't start fast mode ({reason.replace('_', ' ')[:40]})")
    elif state == "cooldown":
        why = "Fast mode has reached its limit for now and comes back by itself"
    elif speed == "standard":
        why = f"{label} doesn't have fast mode yet, so it runs at normal speed" if state == "on" else "Claude Code didn't turn fast mode on"
    else:
        return
    if why != _slow:
        _slow = why
        on_fast()


class Claude:
    """One warm conversation. Started ahead of time so a command never waits for start-up."""

    def __init__(self, tier="haiku", on_limits=lambda info: None, system=None, fast=False):
        about = TIERS[tier]
        self.kind, self.label, self.on_limits, self.fast = tier, about["label"], on_limits, bool(fast and about["fast"])
        if not system:
            import agent  # only now, because agent.py needs this file first
            system = agent.persona(agent.SYSTEM)
        # Drop settings inherited from a parent Claude Code session; keep the user's own API settings.
        env = {k: v for k, v in os.environ.items() if not k.startswith("CLAUDE")}
        env["MAX_THINKING_TOKENS"] = "0"
        self.p = subprocess.Popen(
            [claude_exe(), "-p", "--model", about["id"], "--effort", about["effort"], "--input-format", "stream-json", "--output-format", "stream-json",
             "--include-partial-messages", "--verbose", "--tools", "", "--setting-sources", "", "--strict-mcp-config",
             "--no-session-persistence", "--system-prompt", system] + (["--settings", '{"fastMode": true}'] if self.fast else []),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace",
            env=env, cwd=os.path.dirname(os.path.abspath(__file__)), creationflags=0x08000000)
        self.q = queue.Queue()
        self.open = False  # a reply has not been read to its end
        self.over = threading.Event()  # that reply has fully arrived
        self.error = None
        self.turns, self.used = 0, time.time()
        self.warm = threading.Event()
        threading.Thread(target=self._read, daemon=True).start()
        self._send("Connection check. Reply with done.")
        threading.Thread(target=self._warm, daemon=True).start()

    def _read(self):
        for line in self.p.stdout:
            try:  # quotes inside a reply are escaped, so these only match the message itself
                if '"type":"rate_limit_event"' in line:
                    self.on_limits((json.loads(line).get("rate_limit_info") or {}).get("unifiedWindows") or {})
                elif self.fast and '"type":"result"' in line:
                    d = json.loads(line)
                    if not d.get("is_error"):
                        _fast_news(self.kind, d.get("fast_mode_state"), d.get("fast_mode_disabled_reason"), (d.get("usage") or {}).get("speed"))
            except Exception:  # news for Settings must never cost an answer
                pass
            self.q.put(line)
            if '"type":"result"' in line:
                self.over.set()
        self.over.set()
        self.q.put(None)

    def alive(self):
        return self.p.poll() is None and not (self.warm.is_set() and self.error)

    def _warm(self):
        try:
            for _ in self._reply():
                pass
        except RuntimeError as e:
            self.error = str(e)
        self.warm.set()

    def _send(self, content):
        self.open = True
        self.over.clear()
        try:
            self.p.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": content}}) + "\n")
            self.p.stdin.flush()
        except (OSError, ValueError):  # the program ended, or was closed. _reply() tells why
            pass

    patience = REPLY_TIMEOUT

    def _reply(self, check=lambda: None):
        end, last = time.time() + self.patience, ""
        while True:
            check()
            try:
                line = self.q.get(timeout=0.02)
            except queue.Empty:
                if time.time() > end:
                    raise RuntimeError(f"{self.label} did not answer in time")
                continue
            if line is None:
                self.q.put(None)  # whoever asks next hears it too
                raise RuntimeError("Claude Code stopped. " + last[:200])
            try:
                d = json.loads(line)
            except ValueError:
                last = line.strip()
                continue
            if d["type"] == "stream_event":
                delta = d["event"].get("delta") or {}
                if delta.get("type") == "text_delta":
                    yield delta["text"]
            elif d["type"] == "result":
                self.open = False
                if d.get("is_error"):
                    raise RuntimeError(str(d.get("result") or d.get("subtype"))[:200])
                return

    def cancel(self):
        """Drop the rest of a reply nobody needs. Takes a few milliseconds."""
        if not self.open:
            return
        if not self.over.is_set():
            self.p.stdin.write(json.dumps({"type": "control_request", "request_id": str(time.time()), "request": {"subtype": "interrupt"}}) + "\n")
            self.p.stdin.flush()
        try:
            for _ in self._reply():
                pass
        except RuntimeError:
            if self.open:  # not the expected "interrupted" result: the program is gone or stuck
                raise

    def ask(self, text, picture, check):
        while not self.warm.wait(0.02):
            check()
        if self.error:
            raise RuntimeError(self.error)
        self.cancel()
        self.patience = 60 if cloud.writes_code(text) else REPLY_TIMEOUT
        self.turns, self.used = self.turns + 1, time.time()
        image = [{"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": p}} for p in ([picture] if isinstance(picture, str) else picture or [])]
        self._send(image + [{"type": "text", "text": text}])
        return self._reply(check)

    def close(self):
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.p.pid)], capture_output=True, creationflags=0x08000000)
