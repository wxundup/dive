"""The three ways to search, with scripted replies. No network."""
import json, os, sys, threading, time, unittest
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from PySide6.QtGui import QGuiApplication; qt = QGuiApplication([])
import chatgpt, cloud, research
REPORT = json.dumps({"title": "T", "answer": "A.", "findings": [{"head": "H", "text": "t", "sources": [1, 2]}], "diagram": {"title": "D", "nodes": ["a", "b"], "links": [[0, 1]]}, "sources": [{"url": "https://www.a.org/x/", "title": "A"}, {"url": "https://never.org/", "title": "N"}, {"url": "javascript:alert(1)", "title": "J"}]})


class Link:  # stands in for the connection
    def __init__(self, events): self.events, self.sent = events, None
    def request(self, how, path, body, headers): self.sent = json.loads(body)
    def getresponse(self): return self
    status = 200
    def __iter__(self): return iter(b"data: " + json.dumps(e).encode() + b"\n" for e in self.events)
    def close(self): pass


class Tests(unittest.TestCase):
    def go(self, brain, events):
        link, steps = Link(events), []
        brain._connect = lambda: link; brain._headers = lambda *a: {}
        r = research.run("why", lambda t, k: steps.append(t), threading.Event(), lambda q, saw, stop: research.with_model(brain, q, saw, stop))
        return r, link.sent, steps

    def test_chatgpt(self):
        b = chatgpt.ChatGPT(type("Account", (), {"on": True})(), "p", "m"); b.tools = [{"type": "web_search"}]
        call = lambda a: {"type": "response.output_item.done", "item": {"type": "web_search_call", "action": a}}
        r, sent, steps = self.go(b, [call({"type": "search", "query": "why x", "sources": [{"type": "url", "url": "https://a.org/x"}]}), call({"type": "open_page", "url": "https://a.org/x"}), {"type": "response.output_text.delta", "delta": REPORT}, {"type": "response.completed"}])
        self.assertEqual([s["url"] for s in r["sources"]], ["https://www.a.org/x/"]); self.assertTrue(r["sources"][0]["read"]); self.assertEqual(r["findings"][0]["sources"], [1])
        self.assertEqual(sent["tools"], [{"type": "web_search"}]); self.assertEqual(steps, ["Search why x", "Read a.org"])

    def test_openrouter(self):
        cloud.keystore.load = lambda: "k"
        b = cloud.Cloud("p", next(iter(cloud.MODELS))); b.tools = cloud.WEB
        r, sent, steps = self.go(b, [{"choices": [{"delta": {"content": REPORT, "annotations": [{"type": "url_citation", "url_citation": {"url": "https://a.org/x"}}]}}]}])
        self.assertEqual(len(r["sources"]), 1); self.assertEqual(sent["tools"], cloud.WEB); self.assertEqual(sent["max_tool_calls"], 14)

    def test_nothing_was_looked_up(self):
        with self.assertRaises(RuntimeError): research.run("why", print, threading.Event(), lambda q, saw, stop: REPORT)

    def test_a_report_without_pages_is_refused(self):
        with self.assertRaises(RuntimeError): research.check(json.loads(REPORT), ["https://other.org/"], [])

    def test_stopping(self):
        stop = threading.Event(); stop.set()
        with self.assertRaises(research.Stopped): research.run("why", print, stop, lambda q, saw, stop: REPORT)


if __name__ == "__main__": unittest.main()
