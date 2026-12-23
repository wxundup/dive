"""What the OpenRouter key has cost so far."""
import http.client, json, os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import keystore
c = http.client.HTTPSConnection("openrouter.ai", timeout=15); c.request("GET", "/api/v1/key", headers={"Authorization": "Bearer " + keystore.load()}); print("$%.4f" % json.load(c.getresponse())["data"]["usage"])
