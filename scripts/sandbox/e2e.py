#!/usr/bin/env python3
"""Canopy sandbox E2E — real mouse and keyboard actions against a local page.

Starts a local HTTP server hosting the sandbox page, opens it in a Chrome app
window at the top-left of the main display, then drives it with the canopy act
CLI and checks the event log recorded by the page.

Usage (macOS, Screen Recording + Accessibility permissions granted):

    python3 scripts/sandbox/e2e.py
    python3 scripts/sandbox/e2e.py --canopy ./target/release/canopy

It is deliberately self-contained: no network, no personal data, no test
framework. Every success assertion is an event the page itself recorded
through fetch(), not a screenshot interpretation.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import threading
import time
import urllib.request
from http.server import ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import server as sandbox_server  # noqa: E402

CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
PROFILE = "/tmp/canopy-chrome-profile"

FAILS = []


def check(name, ok, detail=""):
    print(("PASS  " if ok else "FAIL  ") + name + (("  " + detail) if detail else ""))
    if not ok:
        FAILS.append(name)
    return ok


def http_json(base, path):
    return json.loads(urllib.request.urlopen(base + path, timeout=5).read())


class Sandbox:
    def __init__(self, canopy: str):
        self.canopy = canopy
        self.base = None
        self.httpd = None
        self.thread = None
        self.chrome = None

    def start(self):
        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), sandbox_server.Handler)
        self.base = "http://127.0.0.1:%d" % self.httpd.server_address[1]
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()

        shutil.rmtree(PROFILE, ignore_errors=True)
        self.chrome = subprocess.Popen(
            [CHROME, "--app=" + self.base + "/", "--user-data-dir=" + PROFILE,
             "--window-size=1470,956", "--window-position=0,0",
             "--no-first-run", "--no-default-browser-check", "--disable-background-networking",
             "--disable-sync", "--disable-features=Translate,TranslateUI"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        for _ in range(80):
            try:
                layout = http_json(self.base, "/layout")
                if "run" in layout and "_meta" in layout:
                    return layout
            except Exception:
                pass
            time.sleep(0.25)
        raise RuntimeError("sandbox page did not load (is Chrome installed and the screen unlocked?)")

    def stop(self):
        try:
            if self.chrome and self.chrome.poll() is None:
                self.chrome.terminate()
                try:
                    self.chrome.wait(timeout=5)
                except Exception:
                    self.chrome.kill()
        finally:
            if self.httpd:
                self.httpd.shutdown()
        subprocess.run(["pkill", "-f", PROFILE], check=False)

    def act(self, cmd):
        t = time.time()
        r = subprocess.run([self.canopy, "act", cmd], capture_output=True, text=True, timeout=120)
        return r, round(time.time() - t, 2)

    def events(self):
        return http_json(self.base, "/events")

    def reset(self):
        urllib.request.urlopen(self.base + "/reset", timeout=5).read()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--canopy", default=os.environ.get("CANOPY_BIN", shutil.which("canopy") or "./target/release/canopy"))
    ap.add_argument("--keep-open", action="store_true", help="leave Chrome open after the run")
    args = ap.parse_args()

    if not os.path.exists(args.canopy):
        sys.exit("canopy binary not found: %s (pass --canopy PATH)" % args.canopy)

    sb = Sandbox(args.canopy)
    try:
        layout = sb.start()
        meta = layout.get("_meta", {})
        # window.screenY omits the menu bar and the title bar; outerHeight-innerHeight
        # is the chrome height (28 pt here). Calibrated against a screenshot once.
        offset_y = meta.get("outerHeight", 0) - meta.get("innerHeight", 0)

        obs = json.loads(subprocess.run([args.canopy, "observe", "--json"], capture_output=True, text=True).stdout)
        fx = obs["width"] / obs["screen_width"]
        fy = obs["height"] / obs["screen_height"]

        def pt(name):
            e = layout[name]
            return round(e["x"] * fx), round((e["y"] + offset_y) * fy)

        # clean page, page top
        sb.reset()
        sb.act("key cmd+r")
        time.sleep(1.8)
        sb.act("scroll up 20")
        time.sleep(0.6)
        layout = http_json(sb.base, "/layout")

        # 1. single click
        x, y = pt("run")
        _, dt = sb.act("click %d %d" % (x, y))
        ev = sb.events()
        check("single click on Run sandbox check", any(e["e"] == "run_click" for e in ev), "@ (%d,%d) %.2fs" % (x, y, dt))
        check("page counter incremented", any(e["e"] == "run_click" and e["v"].isdigit() and int(e["v"]) >= 1 for e in ev))

        # 2. double click
        x, y = pt("dbl")
        sb.act("double_click %d %d" % (x, y))
        check("double click on Double-click me", any(e["e"] == "dblclick" for e in sb.events()))

        # 3. right click
        x, y = pt("ctx")
        sb.act("click %d %d right" % (x, y))
        check("right click on drop box", any(e["e"] == "rightclick" for e in sb.events()))

        # 4. click text field and type unicode
        x, y = pt("name")
        sb.act("click %d %d" % (x, y))
        sb.act('type "canopy-你好 ok"')
        time.sleep(0.4)
        typed = [e["v"] for e in sb.events() if e["e"] == "typed"]
        check("type unicode text into the input field", "canopy-你好 ok" in typed, "typed=%r" % (typed[-1:] or ["<none>"]))

        # 5. key enter submits the form
        subprocess.run([args.canopy, "--policy", "auto", "act", "key enter"], capture_output=True, text=True)
        time.sleep(0.4)
        check("key enter submits the form", any(e["e"] == "submit" and e["v"] == "canopy-你好 ok" for e in sb.events()))

        # 6. scroll
        sb.act("scroll down 8")
        time.sleep(0.5)
        scrolls = [int(e["v"]) for e in sb.events() if e["e"] == "scroll"]
        check("scroll down moves the page", any(v > 200 for v in scrolls), "scrollY=%r" % (scrolls[-3:],))

        # back to top (layout is viewport-relative)
        sb.act("scroll up 20")
        time.sleep(0.6)
        layout = http_json(sb.base, "/layout")

        # 7. drag puck into drop zone
        x1, y1 = pt("puck")
        x2, y2 = pt("dropzone")
        sb.act("drag %d %d %d %d" % (x1, y1, x2, y2))
        time.sleep(0.4)
        check("drag puck into drop zone", any(e["e"] == "drop" for e in sb.events()), "(%d,%d)->(%d,%d)" % (x1, y1, x2, y2))

        print()
        print("events seen:", " ".join(e["e"] for e in sb.events()))
        if FAILS:
            print("FAILED:", FAILS)
            return 1
        print("ALL SANDBOX CHECKS PASSED")
        return 0
    finally:
        if args.keep_open:
            print("leaving Chrome open on", sb.base)
        else:
            sb.stop()


if __name__ == "__main__":
    sys.exit(main())