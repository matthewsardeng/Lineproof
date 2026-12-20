#!/usr/bin/env bash
# Deterministic real-artifact verification harness for Lineproof (daemon, browser UI, A4 PDF, desktop binary).
set -euo pipefail

export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORKDIR="$(mktemp -d /tmp/lineproof-verify-XXXXXX)"
DAEMON_PID=""
DESKTOP_PID=""
KEEP_ARTIFACTS="${KEEP_ARTIFACTS:-0}"

cleanup() {
  local exit_code=$?
  if [[ -n "$DESKTOP_PID" ]] && kill -0 "$DESKTOP_PID" 2>/dev/null; then
    kill -TERM "$DESKTOP_PID" 2>/dev/null || true
    wait "$DESKTOP_PID" 2>/dev/null || true
  fi
  if [[ -n "$DAEMON_PID" ]] && kill -0 "$DAEMON_PID" 2>/dev/null; then
    kill -TERM "$DAEMON_PID" 2>/dev/null || true
    wait "$DAEMON_PID" 2>/dev/null || true
  fi
  if [[ "$KEEP_ARTIFACTS" == "1" ]]; then
    echo "Keeping verification artifacts at: $WORKDIR"
  else
    rm -rf "$WORKDIR"
  fi
  exit "$exit_code"
}
trap cleanup EXIT

find_chrome() {
  for candidate in google-chrome-stable google-chrome chromium chromium-browser brave; do
    if command -v "$candidate" >/dev/null 2>&1; then
      command -v "$candidate"
      return 0
    fi
  done
  return 1
}

pick_port() {
  python3 - "${LINEPROOF_VERIFY_PORT:-7420}" <<'PY'
import socket, sys
preferred = int(sys.argv[1])
s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
try:
    s.bind(("127.0.0.1", preferred))
    print(preferred)
except OSError:
    s.close()
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.bind(("127.0.0.1", 0))
    print(s.getsockname()[1])
finally:
    s.close()
PY
}

echo "[1/6] Running UI typecheck, unit tests, and production build"
(cd "$REPO_ROOT/ui" && pnpm typecheck && pnpm test && pnpm build)

echo "[2/6] Running Rust workspace tests, clippy, and release builds"
(cd "$REPO_ROOT" && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings)
(cd "$REPO_ROOT" && cargo build --release -p lineproofd)
(cd "$REPO_ROOT" && pnpm tauri build --no-bundle)

DAEMON_BIN="$REPO_ROOT/target/release/lineproofd"
DESKTOP_BIN="$REPO_ROOT/target/release/lineproof"
if [[ ! -x "$DAEMON_BIN" ]]; then
  echo "NOT VERIFIED: missing daemon binary at $DAEMON_BIN" >&2
  exit 1
fi
if [[ ! -x "$DESKTOP_BIN" ]]; then
  echo "NOT VERIFIED: missing desktop binary at $DESKTOP_BIN" >&2
  exit 1
fi

PORT="$(pick_port)"
BASE_URL="http://127.0.0.1:$PORT"
DB_PATH="$WORKDIR/lineproof.db"
TOKEN_PATH="$WORKDIR/lan-token"
DOSSIER_DIR="$WORKDIR/dossier"

echo "[3/6] Starting live headless lineproofd on $BASE_URL and verifying CLI + redaction + hash chain"
"$DAEMON_BIN" run \
  --db "$DB_PATH" \
  --listen "127.0.0.1:$PORT" \
  --interval 1 \
  --token-file "$TOKEN_PATH" \
  >"$WORKDIR/daemon.log" 2>&1 &
DAEMON_PID=$!

SAMPLE_COUNT=0
for _ in $(seq 1 30); do
  if ! kill -0 "$DAEMON_PID" 2>/dev/null; then
    echo "NOT VERIFIED: lineproofd exited early" >&2
    cat "$WORKDIR/daemon.log" >&2
    exit 1
  fi
  SAMPLE_COUNT="$(python3 - "$BASE_URL" <<'PY'
import json, sys, urllib.request
try:
    with urllib.request.urlopen(sys.argv[1] + "/api/v1/timeline?window=1h", timeout=2) as resp:
        if resp.status != 200:
            print(0)
        else:
            data = json.loads(resp.read().decode("utf-8"))
            print(len(data.get("points", [])))
except Exception:
    print(0)
PY
)"
  if [[ "$SAMPLE_COUNT" -ge 3 ]]; then
    break
  fi
  sleep 1
done

if [[ "$SAMPLE_COUNT" -lt 3 ]]; then
  echo "NOT VERIFIED: expected >= 3 live probe samples, got $SAMPLE_COUNT" >&2
  cat "$WORKDIR/daemon.log" >&2
  exit 1
fi

python3 - "$BASE_URL" <<'PY'
import json, sys, urllib.request
base = sys.argv[1]

with urllib.request.urlopen(base + "/", timeout=5) as resp:
    assert resp.status == 200, f"GET / returned {resp.status}"
    csp = resp.headers.get("Content-Security-Policy", "")
    assert "script-src 'self'" in csp and "frame-ancestors 'none'" in csp, f"unexpected CSP: {csp!r}"
    assert resp.headers.get("X-Frame-Options") == "DENY", f"unexpected X-Frame-Options: {resp.headers.get('X-Frame-Options')!r}"
    html = resp.read().decode("utf-8")
    assert "Lineproof UI is not embedded" not in html, "daemon served missing-UI fallback"
    assert '<div id="root">' in html, "embedded index.html missing root mount"
    assert 'src="/theme-init.js"' in html, "missing external theme-init.js script"

with urllib.request.urlopen(base + "/theme-init.js", timeout=5) as resp:
    assert resp.status == 200, f"GET /theme-init.js returned {resp.status}"
    ctype = resp.headers.get("Content-Type", "")
    assert "javascript" in ctype, f"unexpected theme-init.js content-type: {ctype!r}"

with urllib.request.urlopen(base + "/api/status", timeout=5) as resp:
    assert resp.status == 200, f"GET /api/status returned {resp.status}"
    status = json.loads(resp.read().decode("utf-8"))
    for key in ("online", "fault_domain", "avg_rtt_ms", "loss_1h_pct", "outages_24h"):
        assert key in status, f"/api/status missing key {key}"

with urllib.request.urlopen(base + "/api/v1/snapshot", timeout=5) as resp:
    assert resp.status == 200, f"GET /api/v1/snapshot returned {resp.status}"
    snap = json.loads(resp.read().decode("utf-8"))
    assert len(snap.get("chain", [])) == 5, f"expected 5 chain nodes, got {len(snap.get('chain', []))}"
    readiness = snap.get("readiness", {})
    for act in ("video_calls", "gaming", "streaming", "browsing"):
        assert act in readiness, f"readiness missing {act}"
print(f"OK live HTTP API & embedded SPA on {base}")
PY

"$DAEMON_BIN" status --db "$DB_PATH"
"$DAEMON_BIN" status --db "$DB_PATH" --json >/dev/null
"$DAEMON_BIN" mark --db "$DB_PATH" --tag call_froze --note "verify test"
"$DAEMON_BIN" dossier \
  --db "$DB_PATH" \
  --window 1h \
  --redact \
  --monthly-fee 1699 \
  --currency PHP \
  --isp "Test ISP" \
  --out "$DOSSIER_DIR"

for artifact in dossier.html samples.csv evidence.lineproof.json support-script.txt; do
  if [[ ! -s "$DOSSIER_DIR/$artifact" ]]; then
    echo "NOT VERIFIED: missing or empty dossier artifact $DOSSIER_DIR/$artifact" >&2
    exit 1
  fi
done

VERIFY_OK="$("$DAEMON_BIN" verify "$DOSSIER_DIR/evidence.lineproof.json")"
echo "verify intact bundle: $VERIFY_OK"
if [[ "$VERIFY_OK" != VALID* ]]; then
  echo "NOT VERIFIED: intact evidence bundle did not report VALID" >&2
  exit 1
fi

python3 - "$DOSSIER_DIR/evidence.lineproof.json" "$DOSSIER_DIR/tampered.lineproof.json" <<'PY'
import json, sys
src, dst = sys.argv[1], sys.argv[2]
with open(src, "r", encoding="utf-8") as f:
    data = json.load(f)

def flip_hex_char(s: str) -> str:
    ch = s[0]
    replacement = "1" if ch == "0" else "0"
    return replacement + s[1:]

if data.get("entries"):
    data["entries"][0]["entry_hash"] = flip_hex_char(data["entries"][0]["entry_hash"])
elif isinstance(data.get("head_hash"), str) and data["head_hash"]:
    data["head_hash"] = flip_hex_char(data["head_hash"])
else:
    data["tampered"] = True

with open(dst, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2)
PY

set +e
VERIFY_TAMPER="$("$DAEMON_BIN" verify "$DOSSIER_DIR/tampered.lineproof.json" 2>&1)"
TAMPER_RC=$?
set -e
echo "verify tampered bundle (rc=$TAMPER_RC): $VERIFY_TAMPER"
if [[ "$TAMPER_RC" -eq 0 ]] || [[ "$VERIFY_TAMPER" != INVALID* ]]; then
  echo "NOT VERIFIED: tampered evidence bundle did not fail with INVALID" >&2
  exit 1
fi

VERIFY_DB="$("$DAEMON_BIN" verify "$DB_PATH")"
echo "verify live db: $VERIFY_DB"
if [[ "$VERIFY_DB" != VALID* ]]; then
  echo "NOT VERIFIED: live SQLite ledger did not report VALID" >&2
  exit 1
fi

python3 - "$DB_PATH" "$DOSSIER_DIR" <<'PY'
import os, re, sqlite3, sys
db_path, dossier_dir = sys.argv[1], sys.argv[2]
conn = sqlite3.connect(db_path)
raw_ips = set()
for col in ("gateway_ip", "isp_hop_ip"):
    for (val,) in conn.execute(f"SELECT DISTINCT {col} FROM probe_samples WHERE {col} IS NOT NULL"):
        val = val.strip()
        if val:
            raw_ips.add(val)
conn.close()

files = ("dossier.html", "samples.csv", "evidence.lineproof.json", "support-script.txt")
for fname in files:
    content = open(os.path.join(dossier_dir, fname), "r", encoding="utf-8").read()
    for ip in sorted(raw_ips):
        pattern = r"(?<![0-9.])" + re.escape(ip) + r"(?![0-9.])"
        assert not re.search(pattern, content), f"unredacted IP {ip} leaked in {fname}"

html = open(os.path.join(dossier_dir, "dossier.html"), "r", encoding="utf-8").read()
for pat in (r'<script[^>]+src=["\']https?://', r'<link[^>]+href=["\']https?://', r'@import\s+url\(["\']?https?://'):
    assert not re.search(pat, html, re.IGNORECASE), f"external CDN reference matched {pat} in dossier.html"

print(f"OK privacy redaction ({len(raw_ips)} distinct hop IP(s) masked) and zero external CDNs")
PY

CHROME_BIN="$(find_chrome || true)"
if [[ -z "$CHROME_BIN" ]]; then
  echo "INCONCLUSIVE: no Chromium-family browser binary found for UI and PDF proof" >&2
  exit 1
fi

echo "[4/6] Verifying live embedded UI in headless browser ($CHROME_BIN)"
CHROME_BIN="$CHROME_BIN" BASE_URL="$BASE_URL" WORKDIR="$WORKDIR" node <<'JS'
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const chromeBin = process.env.CHROME_BIN;
const baseUrl = process.env.BASE_URL;
const workdir = process.env.WORKDIR;
const profileDir = path.join(workdir, "chrome-profile");

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function main() {
  const proc = spawn(
    chromeBin,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox",
      "--disable-dev-shm-usage",
      "--remote-debugging-port=0",
      `--user-data-dir=${profileDir}`,
      "about:blank",
    ],
    { stdio: ["ignore", "ignore", "pipe"] },
  );

  let stderrBuf = "";
  const wsUrl = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`Timed out waiting for Chrome DevTools endpoint: ${stderrBuf}`)), 15000);
    proc.stderr.on("data", (chunk) => {
      stderrBuf += chunk.toString("utf8");
      const match = stderrBuf.match(/DevTools listening on (ws:\/\/[^\s]+)/);
      if (match) {
        clearTimeout(timer);
        resolve(match[1]);
      }
    });
    proc.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`Chrome exited prematurely with code ${code}: ${stderrBuf}`));
    });
  });

  const debugOrigin = new URL(wsUrl).origin.replace(/^ws:/, "http:");
  let pageWs;
  try {
    const targetRes = await fetch(`${debugOrigin}/json/new?${encodeURIComponent(baseUrl)}`, {
      method: "PUT",
    });
    if (!targetRes.ok) {
      throw new Error(`Failed to open CDP page target: HTTP ${targetRes.status}`);
    }
    const target = await targetRes.json();
    pageWs = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      pageWs.addEventListener("open", resolve, { once: true });
      pageWs.addEventListener("error", reject, { once: true });
    });

    let nextId = 1;
    const pending = new Map();
    const consoleErrors = [];
    const pageExceptions = [];
    const failedRequests = [];
    const reqUrls = new Map();

    pageWs.addEventListener("message", (event) => {
      const msg = JSON.parse(event.data.toString());
      if (msg.id && pending.has(msg.id)) {
        const { resolve, reject } = pending.get(msg.id);
        pending.delete(msg.id);
        if (msg.error) {
          reject(new Error(`CDP ${msg.error.code}: ${msg.error.message}`));
        } else {
          resolve(msg.result);
        }
        return;
      }
      if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") {
        const text = (msg.params.args || []).map((a) => a.value ?? a.description ?? "").join(" ");
        consoleErrors.push(text);
      } else if (msg.method === "Runtime.exceptionThrown") {
        pageExceptions.push(msg.params.exceptionDetails?.text || "uncaught exception");
      } else if (msg.method === "Network.requestWillBeSent") {
        reqUrls.set(msg.params.requestId, msg.params.request.url);
      } else if (msg.method === "Network.loadingFailed") {
        const url = reqUrls.get(msg.params.requestId) || "";
        if (url.startsWith(baseUrl) && !msg.params.canceled && !url.includes("/api/v1/stream")) {
          failedRequests.push(`${url}: ${msg.params.errorText}`);
        }
      }
    });

    function send(method, params = {}) {
      const id = nextId++;
      return new Promise((resolve, reject) => {
        pending.set(id, { resolve, reject });
        pageWs.send(JSON.stringify({ id, method, params }));
      });
    }

    async function evalValue(expression) {
      const res = await send("Runtime.evaluate", {
        expression,
        returnByValue: true,
        awaitPromise: true,
      });
      if (res.exceptionDetails) {
        throw new Error(`JS error: ${res.exceptionDetails.text}`);
      }
      return res.result.value;
    }

    async function setViewport(width, height) {
      await send("Emulation.setDeviceMetricsOverride", {
        width,
        height,
        deviceScaleFactor: 1,
        mobile: width < 600,
      });
      await delay(250);
    }

    async function screenshot(filename) {
      const res = await send("Page.captureScreenshot", { format: "png" });
      fs.writeFileSync(path.join(workdir, filename), Buffer.from(res.data, "base64"));
    }

    async function assertNoOverflowAndNoGradientSlop(label) {
      const metrics = await evalValue(`(() => {
        const scrollWidth = document.documentElement.scrollWidth;
        const innerWidth = window.innerWidth;
        const gradients = [];
        for (const el of document.querySelectorAll("*")) {
          const style = getComputedStyle(el);
          if (/(linear|radial|conic)-gradient\\(/i.test(style.backgroundImage)) {
            gradients.push(el.tagName + "." + (el.className || "").toString().slice(0, 40));
          }
        }
        const smallButtons = [];
        for (const btn of document.querySelectorAll("button")) {
          const rect = btn.getBoundingClientRect();
          if (rect.width > 0 && rect.height > 0 && rect.height < 43.5) {
            smallButtons.push((btn.textContent || btn.getAttribute("aria-label") || "button").trim().slice(0, 32) + ":" + rect.height.toFixed(1));
          }
        }
        const badgeCount = document.querySelectorAll(".lp-badge").length;
        const themeToggleCount = document.querySelectorAll('button[aria-label*="theme" i]').length;
        const bodyUserSelect = getComputedStyle(document.body).userSelect || getComputedStyle(document.body).webkitUserSelect || "";
        const svgEl = document.querySelector("svg[data-seismograph='true']");
        const svgUserSelect = svgEl ? (getComputedStyle(svgEl).userSelect || getComputedStyle(svgEl).webkitUserSelect || "") : "none";
        return { scrollWidth, innerWidth, scrollHeight: document.documentElement.scrollHeight, theme: document.documentElement.dataset.theme, gradients, smallButtons, badgeCount, themeToggleCount, bodyUserSelect, svgUserSelect };
      })()`);
      if (metrics.theme !== "light") {
        throw new Error(`${label}: expected light-mode lock, got theme=${metrics.theme}`);
      }
      if (metrics.themeToggleCount > 0) {
        throw new Error(`${label}: unexpected theme toggle button present`);
      }
      if (metrics.scrollWidth > metrics.innerWidth) {
        throw new Error(`${label}: horizontal overflow (${metrics.scrollWidth} > ${metrics.innerWidth})`);
      }
      if (metrics.gradients.length > 0) {
        throw new Error(`${label}: decorative CSS gradient found on ${metrics.gradients.join(", ")}`);
      }
      if (metrics.smallButtons.length > 0) {
        throw new Error(`${label}: button(s) below 44px touch target: ${metrics.smallButtons.join(", ")}`);
      }
      if (metrics.badgeCount > 0) {
        throw new Error(`${label}: found ${metrics.badgeCount} .lp-badge pill element(s)`);
      }
      if (metrics.bodyUserSelect !== "none" || metrics.svgUserSelect !== "none") {
        throw new Error(`${label}: expected non-selectable chrome/svg (body=${metrics.bodyUserSelect}, svg=${metrics.svgUserSelect})`);
      }
      console.log(`OK ${label}: theme=${metrics.theme} width=${metrics.innerWidth} scrollWidth=${metrics.scrollWidth} scrollHeight=${metrics.scrollHeight} gradients=0 badges=0 userSelect=none touchTargets>=44px`);
    }

    await send("Runtime.enable");
    await send("Page.enable");
    await send("Network.enable");
    await setViewport(1280, 800);
    await send("Page.navigate", { url: baseUrl });

    let hydrated = false;
    for (let i = 0; i < 40; i++) {
      hydrated = await evalValue(`(() => {
        const btn = Array.from(document.querySelectorAll("button")).find((b) => b.textContent.includes("I felt a lag"));
        return Boolean(btn && !btn.disabled && document.body.innerText.includes("Router"));
      })()`);
      if (hydrated) break;
      await delay(250);
    }
    if (!hydrated) {
      throw new Error("Live dashboard did not hydrate within 10s");
    }
    await delay(400);

    await assertNoOverflowAndNoGradientSlop("desktop-light-1280x800");
    await screenshot("ui-desktop-light-1280x800.png");

    const readSampleCount = () =>
      evalValue(`(() => {
        const m = document.body.innerText.match(/(\\d+)\\s+samples?\\b/i);
        return m ? Number(m[1]) : 0;
      })()`);
    const initialSamples = await readSampleCount();
    let liveSamples = initialSamples;
    for (let i = 0; i < 20; i++) {
      await delay(300);
      liveSamples = await readSampleCount();
      if (liveSamples > initialSamples) break;
    }
    if (liveSamples <= initialSamples) {
      throw new Error(`Expected live SSE sample count to increase above ${initialSamples}, got ${liveSamples}`);
    }
    console.log(`OK live SSE timeline append: samples ${initialSamples} -> ${liveSamples}`);

    const uxAudit = await evalValue(`(async () => {
      await document.fonts.ready;
      const loadedFonts = Array.from(document.fonts)
        .filter((f) => f.status === "loaded")
        .map((f) => f.family.replace(/^["']|["']$/g, ""));
      const uniqueFonts = Array.from(new Set(loadedFonts));
      const words = (document.body.innerText || "").trim().split(/\\s+/).filter(Boolean).length;
      const parseRgb = (str) => {
        const m = str.match(/rgba?\\((\\d+),\\s*(\\d+),\\s*(\\d+)/);
        return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : [255, 255, 255];
      };
      const luminance = ([r, g, b]) => {
        const ch = [r, g, b].map((v) => {
          const s = v / 255;
          return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
        });
        return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
      };
      const contrast = (fg, bg) => {
        const l1 = luminance(parseRgb(fg));
        const l2 = luminance(parseRgb(bg));
        return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
      };
      const h1 = document.querySelector("h1");
      const primaryBtn = document.querySelector(".lp-btn-primary");
      const mutedLabel = document.querySelector(".lp-card.lp-kpi-card span");
      const darkHeroCard = document.querySelector(".lp-card-dark.lp-kpi-card");
      const darkHeroLabel = darkHeroCard?.querySelector("span");
      const h1Contrast = h1 ? contrast(getComputedStyle(h1).color, "rgb(255, 255, 255)") : 0;
      const btnContrast = primaryBtn ? contrast(getComputedStyle(primaryBtn).color, getComputedStyle(primaryBtn).backgroundColor) : 0;
      const mutedContrast = mutedLabel ? contrast(getComputedStyle(mutedLabel).color, "rgb(255, 255, 255)") : 0;
      const darkHeroContrast = darkHeroLabel && darkHeroCard ? contrast(getComputedStyle(darkHeroLabel).color, getComputedStyle(darkHeroCard).backgroundColor) : 0;
      return {
        uniqueFonts,
        words,
        scrollHeight: document.documentElement.scrollHeight,
        h1Contrast: Number(h1Contrast.toFixed(2)),
        btnContrast: Number(btnContrast.toFixed(2)),
        mutedContrast: Number(mutedContrast.toFixed(2)),
        darkHeroContrast: Number(darkHeroContrast.toFixed(2)),
      };
    })()`);
    if (uxAudit.scrollHeight > 860) {
      throw new Error(`Overview too tall at 1280x800: scrollHeight=${uxAudit.scrollHeight}`);
    }
    if (uxAudit.h1Contrast < 4.5 || uxAudit.btnContrast < 4.5 || uxAudit.mutedContrast < 4.5 || uxAudit.darkHeroContrast < 4.5) {
      throw new Error(`WCAG AA contrast failure: ${JSON.stringify(uxAudit)}`);
    }
    console.log(`OK pstack UX audit: words=${uxAudit.words} height=${uxAudit.scrollHeight}px fonts=${uxAudit.uniqueFonts.join("+")} contrast(h1=${uxAudit.h1Contrast},btn=${uxAudit.btnContrast},muted=${uxAudit.mutedContrast},darkHero=${uxAudit.darkHeroContrast})`);

    await setViewport(360, 800);
    await assertNoOverflowAndNoGradientSlop("mobile-light-360x800");
    await screenshot("ui-mobile-light-360x800.png");

    await setViewport(1280, 800);

    // Keyboard navigation and native dialog focus-return checks.
    const tabSequence = await evalValue(`(() => {
      document.activeElement?.blur?.();
      return document.querySelectorAll('button:not([disabled]), a[href], input, select, textarea').length;
    })()`);
    if (tabSequence < 5) {
      throw new Error(`Expected >= 5 focusable controls, got ${tabSequence}`);
    }
    for (let i = 0; i < 3; i++) {
      await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    }
    const activeAfterTab = await evalValue(`document.activeElement?.tagName || "NONE"`);
    if (activeAfterTab === "BODY" || activeAfterTab === "NONE") {
      throw new Error(`Tab navigation did not focus an interactive control (got ${activeAfterTab})`);
    }

    async function verifyDialogKeyboard(buttonText) {
      const focused = await evalValue(`(() => {
        const btn = Array.from(document.querySelectorAll("button")).find((b) => b.textContent.includes(${JSON.stringify(buttonText)}));
        if (!btn) return false;
        btn.focus();
        return document.activeElement === btn;
      })()`);
      if (!focused) {
        throw new Error(`Could not focus trigger button "${buttonText}"`);
      }
      await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
      await delay(200);
      const openState = await evalValue(`(() => {
        const dlg = document.querySelector("dialog[open]");
        return { open: Boolean(dlg), focusInside: Boolean(dlg && dlg.contains(document.activeElement)) };
      })()`);
      if (!openState.open || !openState.focusInside) {
        throw new Error(`Dialog for "${buttonText}" failed open/focus check: ${JSON.stringify(openState)}`);
      }
      await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await delay(200);
      const closedState = await evalValue(`(() => {
        const dlg = document.querySelector("dialog[open]");
        const activeText = (document.activeElement?.textContent || "").trim();
        return { open: Boolean(dlg), activeText };
      })()`);
      if (closedState.open || !closedState.activeText.includes(buttonText)) {
        throw new Error(`Dialog for "${buttonText}" failed Escape focus return: ${JSON.stringify(closedState)}`);
      }
      console.log(`OK WCAG keyboard open/Escape focus return: "${buttonText}"`);
    }

    await verifyDialogKeyboard("Guide");
    await verifyDialogKeyboard("I felt a lag");
    await verifyDialogKeyboard("Export ISP report");

    // Interactive chart window switch and keyboard sample inspection journey.
    await evalValue(`Array.from(document.querySelectorAll('[aria-label="Timeline window"] button')).find((b) => b.textContent.trim() === "1h")?.click()`);
    await delay(250);
    const active1h = await evalValue(`Array.from(document.querySelectorAll('[aria-label="Timeline window"] button')).find((b) => b.textContent.trim() === "1h")?.getAttribute("aria-pressed")`);
    if (active1h !== "true") {
      throw new Error(`Window switch to 1h failed (aria-pressed=${active1h})`);
    }
    await evalValue(`Array.from(document.querySelectorAll('[aria-label="Timeline window"] button')).find((b) => b.textContent.trim() === "24h")?.click()`);
    await delay(250);
    await evalValue(`document.querySelector('.seismograph-stage')?.focus()`);
    await send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowRight", code: "ArrowRight", windowsVirtualKeyCode: 39 });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowRight", code: "ArrowRight", windowsVirtualKeyCode: 39 });
    await delay(150);
    const inspectingText = await evalValue(`document.querySelector('[data-readout="true"]')?.textContent || ""`);
    if (!inspectingText.includes("Inspecting")) {
      throw new Error(`Chart ArrowRight inspection failed (readout=${inspectingText})`);
    }
    await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await delay(150);
    console.log("OK interactive chart window switch + ArrowRight/Escape inspection");

    // Graph Simple/Compare mode switch and legend toggle check.
    await evalValue(`Array.from(document.querySelectorAll('[aria-label="Graph detail mode"] button')).find((b) => b.textContent.trim() === "Simple")?.click()`);
    await delay(100);
    const isSimple = await evalValue(`document.querySelector("svg[data-seismograph='true']")?.getAttribute("data-mode") === "simple"`);
    if (!isSimple) {
      throw new Error("Graph Simple mode toggle failed");
    }
    await evalValue(`Array.from(document.querySelectorAll('[aria-label="Graph detail mode"] button')).find((b) => b.textContent.trim() === "Compare")?.click()`);
    await delay(100);
    console.log("OK interactive graph Simple/Compare mode toggle");

    // Graph legend toggle check.
    await evalValue(`Array.from(document.querySelectorAll('[aria-label="Toggle graph lines"] button')).find((b) => b.textContent.trim() === "Router")?.click()`);
    await delay(100);
    const routerOff = await evalValue(`Array.from(document.querySelectorAll('[aria-label="Toggle graph lines"] button')).find((b) => b.textContent.trim() === "Router")?.getAttribute("aria-pressed") === "false"`);
    if (!routerOff) {
      throw new Error("Graph legend Router toggle failed");
    }
    await evalValue(`Array.from(document.querySelectorAll('[aria-label="Toggle graph lines"] button')).find((b) => b.textContent.trim() === "Router")?.click()`);
    await delay(100);
    console.log("OK interactive graph legend series toggle");

    // Expandable connection-path explainability check.
    await evalValue(`document.querySelector('[data-node-id="router"] button')?.click()`);
    await delay(120);
    const spineToggle = await evalValue(`document.querySelector('[data-node-id="router"] button')?.getAttribute("aria-expanded") === "true"`);
    if (!spineToggle) {
      throw new Error("Connection path router row failed to expand explanation");
    }
    await evalValue(`document.querySelector('[data-node-id="router"] button')?.click()`);
    await delay(100);
    console.log("OK expandable connection path explainability toggle");

    await evalValue(`Array.from(document.querySelectorAll("button")).find((b) => b.textContent.trim() === "Logs & Proof").click()`);
    await delay(300);
    const hasForensic = await evalValue(`Boolean(document.querySelector('[aria-label="Forensic diagnostics"]')) && document.body.innerText.includes("Response time breakdown") && document.body.innerText.includes("Website lookup speed (DNS)") && !document.querySelector('form[aria-label="Node switcher"]')`);
    if (!hasForensic) {
      throw new Error("Logs & Proof panel did not render after clicking Logs & Proof");
    }
    await assertNoOverflowAndNoGradientSlop("desktop-forensic-1280x800");
    await evalValue(`document.querySelector('[aria-label="Forensic diagnostics"]').scrollIntoView({ block: "start" })`);
    await delay(200);
    await screenshot("ui-desktop-forensic-1280x800.png");

    await evalValue(`Array.from(document.querySelectorAll("button")).find((b) => b.textContent.trim() === "Devices").click()`);
    await delay(300);
    await assertNoOverflowAndNoGradientSlop("desktop-nodes-1280x800");
    await screenshot("ui-desktop-nodes-1280x800.png");

    await send("Page.navigate", { url: `${baseUrl}/?demo=1` });
    await delay(800);
    await assertNoOverflowAndNoGradientSlop("desktop-demo-1280x800");
    const demoHeight = await evalValue(`document.documentElement.scrollHeight`);
    if (demoHeight > 800) {
      throw new Error(`Demo Overview overflows 1280x800 fold: scrollHeight=${demoHeight}`);
    }
    await screenshot("ui-desktop-demo-1280x800.png");

    if (consoleErrors.length > 0) {
      throw new Error(`Console errors detected: ${consoleErrors.join(" | ")}`);
    }
    if (pageExceptions.length > 0) {
      throw new Error(`Page exceptions detected: ${pageExceptions.join(" | ")}`);
    }
    if (failedRequests.length > 0) {
      throw new Error(`Failed same-origin requests: ${failedRequests.join(" | ")}`);
    }
    console.log("OK browser console errors=0, page exceptions=0, failed requests=0");
  } finally {
    if (pageWs && pageWs.readyState === WebSocket.OPEN) {
      pageWs.close();
    }
    proc.kill("SIGTERM");
    await new Promise((resolve) => {
      const timer = setTimeout(resolve, 3000);
      proc.once("exit", () => {
        clearTimeout(timer);
        resolve();
      });
    });
  }
}

main().catch((err) => {
  console.error(`NOT VERIFIED (browser): ${err.message}`);
  process.exit(1);
});
JS

echo "[5/6] Rendering A4 PDF dossier and converting pages to PNG"
PDF_PATH="$WORKDIR/lineproof-dossier.pdf"
"$CHROME_BIN" \
  --headless=new \
  --disable-gpu \
  --no-sandbox \
  --no-pdf-header-footer \
  --print-to-pdf="$PDF_PATH" \
  "file://$DOSSIER_DIR/dossier.html" >/dev/null 2>&1

if [[ ! -s "$PDF_PATH" ]]; then
  echo "NOT VERIFIED: PDF dossier was not created at $PDF_PATH" >&2
  exit 1
fi
python3 - "$PDF_PATH" <<'PY'
import sys
with open(sys.argv[1], "rb") as f:
    head = f.read(5)
assert head == b"%PDF-", f"invalid PDF header: {head!r}"
print(f"OK PDF header valid ({sys.argv[1]})")
PY

if ! command -v pdftoppm >/dev/null 2>&1; then
  echo "INCONCLUSIVE: pdftoppm missing for PDF page rasterization" >&2
  exit 1
fi
pdftoppm -png -r 150 "$PDF_PATH" "$WORKDIR/pdf-page"
PDF_PAGES=("$WORKDIR"/pdf-page-*.png)
if [[ "${#PDF_PAGES[@]}" -eq 0 ]] || [[ ! -s "${PDF_PAGES[0]}" ]]; then
  echo "NOT VERIFIED: pdftoppm produced no PNG pages" >&2
  exit 1
fi
if command -v pdftotext >/dev/null 2>&1; then
  pdftotext "$PDF_PATH" "$WORKDIR/pdf-text.txt"
  python3 - "$DB_PATH" "$WORKDIR/pdf-text.txt" <<'PY'
import re, sqlite3, sys
db_path, text_path = sys.argv[1], sys.argv[2]
text = open(text_path, "r", encoding="utf-8").read()
assert "Integrity Proof:" in text, "PDF clipped before 'Integrity Proof:'"
assert "Billing Credit Request:" in text, "PDF clipped before 'Billing Credit Request:'"
conn = sqlite3.connect(db_path)
raw_ips = set()
for col in ("gateway_ip", "isp_hop_ip"):
    for (val,) in conn.execute(f"SELECT DISTINCT {col} FROM probe_samples WHERE {col} IS NOT NULL"):
        val = val.strip()
        if val:
            raw_ips.add(val)
conn.close()
for ip in sorted(raw_ips):
    pattern = r"(?<![0-9.])" + re.escape(ip) + r"(?![0-9.])"
    assert not re.search(pattern, text), f"unredacted IP {ip} leaked in rendered PDF"
print("OK PDF text completeness and redaction check")
PY
fi
echo "OK rendered ${#PDF_PAGES[@]} PDF page PNG(s)"

echo "[6/6] Launching isolated Tauri v2 desktop binary"
if [[ -z "${DISPLAY:-}" && -z "${WAYLAND_DISPLAY:-}" ]]; then
  echo "INCONCLUSIVE: desktop GUI proof skipped (neither DISPLAY nor WAYLAND_DISPLAY is set)" >&2
  exit 1
fi

DESKTOP_DATA="$WORKDIR/desktop-data"
mkdir -p "$DESKTOP_DATA"
LINEPROOF_DATA_DIR="$DESKTOP_DATA" "$DESKTOP_BIN" >"$WORKDIR/desktop.log" 2>&1 &
DESKTOP_PID=$!

DESKTOP_SAMPLES=0
for _ in $(seq 1 20); do
  if ! kill -0 "$DESKTOP_PID" 2>/dev/null; then
    echo "NOT VERIFIED: desktop binary exited early" >&2
    cat "$WORKDIR/desktop.log" >&2
    exit 1
  fi
  if [[ -f "$DESKTOP_DATA/lineproof.db" ]]; then
    DESKTOP_SAMPLES="$(python3 - "$DESKTOP_DATA/lineproof.db" <<'PY'
import sqlite3, sys
try:
    conn = sqlite3.connect(sys.argv[1])
    count = conn.execute("SELECT COUNT(*) FROM probe_samples").fetchone()[0]
    conn.close()
    print(count)
except Exception:
    print(0)
PY
)"
    if [[ "$DESKTOP_SAMPLES" -ge 1 ]]; then
      break
    fi
  fi
  sleep 1
done

if [[ "$DESKTOP_SAMPLES" -lt 1 ]]; then
  echo "NOT VERIFIED: desktop binary did not record a probe sample within 20s" >&2
  cat "$WORKDIR/desktop.log" >&2
  exit 1
fi

kill -TERM "$DESKTOP_PID"
set +e
wait "$DESKTOP_PID"
DESKTOP_RC=$?
set -e
DESKTOP_PID=""

if [[ "$DESKTOP_RC" -ne 0 && "$DESKTOP_RC" -ne 143 ]]; then
  echo "NOT VERIFIED: desktop binary exited with unexpected code $DESKTOP_RC" >&2
  cat "$WORKDIR/desktop.log" >&2
  exit 1
fi
if grep -q "panicked at" "$WORKDIR/desktop.log"; then
  echo "NOT VERIFIED: desktop binary panicked" >&2
  cat "$WORKDIR/desktop.log" >&2
  exit 1
fi

DESKTOP_VERIFY="$("$DAEMON_BIN" verify "$DESKTOP_DATA/lineproof.db")"
if [[ "$DESKTOP_VERIFY" != VALID* ]]; then
  echo "NOT VERIFIED: desktop SQLite ledger failed verify: $DESKTOP_VERIFY" >&2
  exit 1
fi
echo "OK desktop binary (samples=$DESKTOP_SAMPLES, exit_rc=$DESKTOP_RC, ledger=$DESKTOP_VERIFY)"

kill -TERM "$DAEMON_PID"
set +e
wait "$DAEMON_PID"
DAEMON_RC=$?
set -e
DAEMON_PID=""
if [[ "$DAEMON_RC" -ne 0 && "$DAEMON_RC" -ne 143 ]]; then
  echo "NOT VERIFIED: lineproofd exited with unexpected code $DAEMON_RC" >&2
  cat "$WORKDIR/daemon.log" >&2
  exit 1
fi

echo "VERIFIED: daemon ($SAMPLE_COUNT live samples, tamper check, redaction), UI (4 screenshots, WCAG keyboard nav), A4 PDF (${#PDF_PAGES[@]} page(s)), desktop binary ($DESKTOP_SAMPLES sample(s), rc=$DESKTOP_RC)"
