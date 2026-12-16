#!/usr/bin/env python3
"""Local sandbox page for verifying Canopy's real mouse/keyboard control.

Serves one self-contained HTML page and records the events it receives.
No network, no personal data.
"""
import json, threading, time
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
from urllib.parse import urlparse, parse_qs
from pathlib import Path

HERE = Path(__file__).resolve().parent
PAGE = HERE / "page.html"

STATE = {"events": [], "layout": {}}
LOCK = threading.Lock()

class Handler(SimpleHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _send(self, code, body, ctype="application/json"):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        p = urlparse(self.path)
        if p.path == "/":
            body = PAGE.read_bytes()
            self._send(200, body, "text/html; charset=utf-8")
        elif p.path == "/event":
            q = parse_qs(p.query)
            with LOCK:
                STATE["events"].append({"t": round(time.time(), 3), "e": q.get("e", [""])[0], "v": q.get("v", [""])[0]})
            self._send(200, b'{"ok":true}')
        elif p.path == "/events":
            with LOCK:
                self._send(200, json.dumps(STATE["events"]).encode())
        elif p.path == "/layout":
            with LOCK:
                self._send(200, json.dumps(STATE["layout"]).encode())
        elif p.path == "/state":
            with LOCK:
                self._send(200, json.dumps(STATE).encode())
        elif p.path == "/reset":
            with LOCK:
                STATE["events"] = []
            self._send(200, b'{"ok":true}')
        elif p.path == "/done":
            with LOCK:
                STATE["events"].append({"t": round(time.time(), 3), "e": "nav_done", "v": ""})
            self._send(200, b"<html><body style='font-family:sans-serif'><h1>done</h1></body></html>", "text/html")
        else:
            self._send(404, b"not found")

    def do_POST(self):
        p = urlparse(self.path)
        n = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(n)
        if p.path == "/layout":
            try:
                with LOCK:
                    STATE["layout"] = json.loads(body or b"{}")
            except Exception:
                pass
            self._send(200, b'{"ok":true}')
        else:
            self._send(404, b"not found")


def main():
    import sys
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 0
    srv = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    print(srv.server_address[1], flush=True)
    srv.serve_forever()

if __name__ == "__main__":
    main()
