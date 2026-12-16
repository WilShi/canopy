# Sandbox E2E

A local, self-contained page + driver that proves Canopy's real macOS input synthesis works.

```text
scripts/sandbox/
  page.html    the page (6 tasks + 24-row scroll target)
  server.py    tiny HTTP server; records the page's fetch() events
  e2e.py       spins both up, opens Chrome in app mode, drives it with `canopy act`
```

## Run it

macOS with Screen Recording + Accessibility permissions for your terminal:

```bash
cargo build --release
python3 scripts/sandbox/e2e.py --canopy ./target/release/canopy
```

It produces:

```text
PASS  single click on Run sandbox check  @ (142,234) 0.27s
PASS  page counter incremented
PASS  double click on Double-click me
PASS  right click on drop box
PASS  type unicode text into the input field  typed=['canopy-你好 ok']
PASS  key enter submits the form
PASS  scroll down moves the page  scrollY=[170, 256, 306]
PASS  drag puck into drop zone  (637,594)->(845,593)
```

## How success is judged

Not by screenshot interpretation: the page posts every DOM event to `/event?...` over
`fetch()`, and the driver asserts on that server-side event log.

## Coordinates

- The page reports each element's centre via `getBoundingClientRect()` plus `window.screenX/screenY`.
- `window.screenY` omits the menu bar and the window title bar on macOS, so the driver adds
  `outerHeight − innerHeight` (28 pt here) to get the viewport top.
- screen points → screenshot pixels: `pt × width/screen_width` and `pt × height/screen_height`
  from `canopy observe --json`.
- `canopy act` consumes screenshot pixels and the platform maps them back to display points.

The driver starts a fresh Chrome process with `--user-data-dir=/tmp/canopy-chrome-profile`
and an app window at (0,0) sized 1470×956, so no personal browsing data is involved.
