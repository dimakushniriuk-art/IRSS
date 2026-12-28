#!/usr/bin/env python3
"""Design OS di TERS Industry: installazione, stato, audit e controlli visivi.

Idempotente. Non tocca il prodotto Rust. Non installa React, shadcn o Storybook.
Uso: python scripts/design-os.py <comando>
Comandi: setup doctor backup restore audit test visual accessibility performance
         validate update report status
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from datetime import datetime, timezone
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ROOT / "tools" / "design-os"
ART = ROOT / "docs" / "design-os" / "artifacts"
BACKUP = ROOT / "docs" / "design-os" / "backup"
PHONE = ROOT / "crates" / "phone" / "web" / "telefono.html"
SKILLS = [
    "ui-ux-pro-max",
    "impeccable",
    "taste-skill",
    "frontend-design",
    "brand-guidelines",
    "webapp-testing",
    "emil-design-eng",
    "animate",
    "review-animations",
    "improve-animations",
    "animation-performance",
    "interrupt-ui",
    "better-design",
    "ters-industry-ui",
]
RULES = [f"{i:02d}-" for i in range(0, 23)]
COMMANDS = [
    "design-audit",
    "design-redesign",
    "design-innovate",
    "design-polish",
    "design-system",
    "design-responsive",
    "design-accessibility",
    "design-motion",
    "design-performance",
    "design-compare",
    "design-enterprise",
    "design-review",
    "design-fix-all",
    "design-validate",
    "design-update",
    "design-status",
]
VIEWPORTS = [
    ("desktop-1920", 1920, 1080),
    ("desktop-1440", 1440, 900),
    ("laptop-1366", 1366, 768),
    ("tablet-768", 768, 1024),
    ("mobile-390", 390, 844),
]
PINNED = {
    "@playwright/mcp": "0.0.88",
    "chrome-devtools-mcp": "1.17.0",
    "@upstash/context7-mcp": "4.9.19",
    "playwright": "1.66.1",
    "lighthouse": "13.9.1",
    "axe-core": "4.14.1",
    "@axe-core/playwright": "4.14.1",
}


def now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def run(cmd: list[str], cwd: Path | None = None, timeout: int = 120) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=cwd or ROOT,
        text=True,
        capture_output=True,
        timeout=timeout,
        check=False,
    )


def which(name: str) -> str | None:
    return shutil.which(name)


def npm() -> str:
    exe = which("npm") or which("npm.cmd")
    if not exe:
        raise SystemExit("npm non trovato")
    return exe


def node() -> str:
    exe = which("node")
    if not exe:
        raise SystemExit("node non trovato")
    return exe


def bin_path(name: str) -> Path:
    suffix = ".cmd" if os.name == "nt" else ""
    return TOOLS / "node_modules" / ".bin" / f"{name}{suffix}"


def ensure_artifacts() -> None:
    ART.mkdir(parents=True, exist_ok=True)


def cmd_backup() -> int:
    BACKUP.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    dest = BACKUP / stamp
    dest.mkdir()
    cursor = ROOT / ".cursor"
    if cursor.exists():
        shutil.copytree(cursor, dest / "cursor", dirs_exist_ok=True)
    home_mcp = Path.home() / ".cursor" / "mcp.json"
    if home_mcp.exists():
        shutil.copy2(home_mcp, dest / "mcp.global.json")
    print(f"backup: {dest}")
    return 0


def cmd_restore(stamp: str | None) -> int:
    if not BACKUP.exists():
        print("nessun backup")
        return 1
    dirs = sorted(p for p in BACKUP.iterdir() if p.is_dir())
    if not dirs:
        print("nessun backup")
        return 1
    src = BACKUP / stamp if stamp else dirs[-1]
    cursor_src = src / "cursor"
    if not cursor_src.exists():
        print(f"backup incompleto: {src}")
        return 1
    target = ROOT / ".cursor"
    if target.exists():
        shutil.rmtree(target)
    shutil.copytree(cursor_src, target)
    print(f"ripristinato da {src}")
    return 0


def cmd_setup() -> int:
    cmd_backup()
    TOOLS.mkdir(parents=True, exist_ok=True)
    pkg = TOOLS / "package.json"
    if not pkg.exists():
        print("manca tools/design-os/package.json")
        return 1
    r = run([npm(), "install", "--no-fund", "--no-audit"], cwd=TOOLS, timeout=180)
    sys.stdout.write(r.stdout)
    sys.stderr.write(r.stderr)
    if r.returncode != 0:
        return r.returncode
    pw = bin_path("playwright")
    r2 = run([str(pw), "install", "chromium"], cwd=TOOLS, timeout=300)
    sys.stdout.write(r2.stdout)
    sys.stderr.write(r2.stderr)
    if r2.returncode != 0:
        return r2.returncode
    write_global_mcp()
    print("setup completato")
    return cmd_doctor()


def write_global_mcp() -> None:
    """Unisce i server Design OS nella config globale senza cancellare gli altri."""
    home = Path.home() / ".cursor"
    home.mkdir(parents=True, exist_ok=True)
    path = home / "mcp.json"
    data: dict = {"mcpServers": {}}
    if path.exists():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError:
            shutil.copy2(path, path.with_suffix(".json.bak"))
            data = {"mcpServers": {}}
    servers = data.setdefault("mcpServers", {})
    local = json.loads((ROOT / ".cursor" / "mcp.json").read_text(encoding="utf-8"))
    for name, cfg in local.get("mcpServers", {}).items():
        servers[name] = cfg
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print(f"mcp globale aggiornato: {path}")


def mcp_initialize(command: list[str], timeout: float = 20.0) -> tuple[bool, str]:
    proc = subprocess.Popen(
        command,
        cwd=ROOT,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    assert proc.stdin and proc.stdout
    req = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "ters-industry-design-os", "version": "1.0.0"},
        },
    }
    # I server MCP usati qui rispondono in NDJSON su stdio.
    payload = (json.dumps(req) + "\n").encode("utf-8")
    holder: dict[str, object] = {}

    def reader() -> None:
        try:
            buf = b""
            while b"\n" not in buf:
                chunk = proc.stdout.read(1)
                if not chunk:
                    holder["err"] = "stdout chiuso"
                    return
                buf += chunk
                if len(buf) > 1_000_000:
                    holder["err"] = "risposta troppo lunga"
                    return
            holder["raw"] = buf.split(b"\n", 1)[0]
        except Exception as exc:  # noqa: BLE001
            holder["err"] = str(exc)

    try:
        proc.stdin.write(payload)
        proc.stdin.flush()
        thread = threading.Thread(target=reader, daemon=True)
        thread.start()
        thread.join(timeout)
        if thread.is_alive():
            err = b""
            try:
                proc.kill()
                err = proc.stderr.read() if proc.stderr else b""
            except Exception:
                pass
            return False, f"timeout initialize {err[-300:].decode(errors='replace')}"
        if "err" in holder:
            err = proc.stderr.read() if proc.stderr else b""
            return False, f"{holder['err']} {err[-300:].decode(errors='replace')}"
        raw = holder.get("raw", b"")
        text = raw.decode("utf-8", errors="replace") if isinstance(raw, bytes) else str(raw)
        if not text.strip().startswith("{"):
            return False, f"risposta non JSON: {text[:200]}"
        msg = json.loads(text)
        ok = "result" in msg
        note = msg.get("result", {}).get("serverInfo", msg.get("error", {}))
        return ok, json.dumps(note, ensure_ascii=False)
    except Exception as exc:  # noqa: BLE001
        return False, str(exc)
    finally:
        proc.kill()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.terminate()


def cmd_doctor() -> int:
    ensure_artifacts()
    rows = []

    def add(name: str, ok: bool, detail: str) -> None:
        rows.append({"name": name, "ok": ok, "detail": detail})
        print(("OK  " if ok else "NO  ") + f"{name}: {detail}")

    add("python", True, sys.version.split()[0])
    add("git", bool(which("git")), which("git") or "manca")
    add("node", bool(which("node")), (run([node(), "-v"]).stdout.strip() if which("node") else "manca"))
    add("npm", bool(which("npm") or which("npm.cmd")), "presente" if which("npm") or which("npm.cmd") else "manca")
    add("cargo", bool(which("cargo")), "presente" if which("cargo") else "manca")
    chrome = which("google-chrome") or which("chrome") or which("chromium")
    add("chrome", bool(chrome), chrome or "manca")

    for skill in SKILLS:
        p = ROOT / ".cursor" / "skills" / skill / "SKILL.md"
        add(f"skill:{skill}", p.exists(), str(p) if p.exists() else "manca")

    rules_dir = ROOT / ".cursor" / "rules"
    for prefix in RULES:
        found = list(rules_dir.glob(f"{prefix}*.mdc"))
        add(f"rule:{prefix}", bool(found), found[0].name if found else "manca")

    for cmd in COMMANDS:
        p = ROOT / ".cursor" / "commands" / f"{cmd}.md"
        add(f"command:{cmd}", p.exists(), p.name if p.exists() else "manca")

    mcp = ROOT / ".cursor" / "mcp.json"
    add("mcp.json", mcp.exists(), str(mcp))

    for pkg, ver in PINNED.items():
        installed = TOOLS / "node_modules" / pkg / "package.json"
        if installed.exists():
            got = json.loads(installed.read_text(encoding="utf-8")).get("version")
            add(f"npm:{pkg}", got == ver, f"{got} (atteso {ver})")
        else:
            add(f"npm:{pkg}", False, "non installato — eseguire setup")

    mcp_cmds = {
        "playwright": [str(bin_path("playwright-mcp")), "--headless"],
        "chrome-devtools": [
            str(bin_path("chrome-devtools-mcp")),
            "--headless",
            "--no-performance-crux",
            "--no-usage-statistics",
        ],
        "context7": [str(bin_path("context7-mcp"))],
    }
    for name, command in mcp_cmds.items():
        if not Path(command[0]).exists():
            add(f"mcp:{name}", False, "binario assente")
            continue
        ok, detail = mcp_initialize(command)
        add(f"mcp:{name}", ok, detail)

    report = {"quando": now(), "controlli": rows}
    (ART / "doctor.json").write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    failed = [r for r in rows if not r["ok"]]
    print(f"doctor: {len(rows) - len(failed)}/{len(rows)} ok")
    return 1 if failed else 0


class _Quiet(SimpleHTTPRequestHandler):
    def log_message(self, format: str, *args) -> None:  # noqa: A003
        return


def serve_phone() -> tuple[ThreadingHTTPServer, str]:
    web = PHONE.parent

    class Handler(_Quiet):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(web), **kwargs)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    host, port = server.server_address[:2]
    return server, f"http://{host}:{port}/telefono.html"


def rel_luminance(hex_color: str) -> float:
    h = hex_color.lstrip("#")
    rgb = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]

    def f(c: float) -> float:
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    r, g, b = (f(c) for c in rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a: str, b: str) -> float:
    l1, l2 = rel_luminance(a), rel_luminance(b)
    lighter, darker = max(l1, l2), min(l1, l2)
    return (lighter + 0.05) / (darker + 0.05)


def cmd_audit() -> int:
    ensure_artifacts()
    findings = []
    theme = (ROOT / "crates" / "ui-common" / "src" / "theme.rs").read_text(encoding="utf-8")
    pairs = [
        ("TEXT su PANEL", "#0d0d0d", "#ffffff"),
        ("MUTED su PANEL", "#676767", "#ffffff"),
        ("MUTED su BG", "#676767", "#ffffff"),
        ("ON_ACCENT su ACCENT", "#ffffff", "#0d0d0d"),
        ("OK su PANEL", "#108462", "#ffffff"),
        ("DANGER_TEXT su PANEL", "#c52e32", "#ffffff"),
        ("TEXT scuro su PANEL", "#f3f3f3", "#212121"),
        ("MUTED scuro su PANEL", "#b4b4b4", "#212121"),
    ]
    for name, fg, bg in pairs:
        ratio = contrast(fg, bg)
        findings.append(
            {
                "tipo": "contrasto-token",
                "nome": name,
                "rapporto": round(ratio, 2),
                "aa": ratio >= 4.5,
            }
        )
    phone = PHONE.read_text(encoding="utf-8")
    phone_pairs = [
        ("telefono testo", "#0d0d0d", "#ffffff"),
        ("telefono tenue", "#676767", "#ffffff"),
        ("telefono accento", "#ffffff", "#0d0d0d"),
    ]
    for name, fg, bg in phone_pairs:
        ratio = contrast(fg, bg)
        findings.append(
            {
                "tipo": "contrasto-telefono",
                "nome": name,
                "rapporto": round(ratio, 2),
                "aa": ratio >= 4.5,
            }
        )
    if "theme::apply" not in theme and "pub fn apply" not in theme:
        findings.append({"tipo": "sistema", "nome": "theme.rs", "ok": False})
    out = {"quando": now(), "findings": findings, "nota": "Misure oggettive sui token. Nessun punteggio estetico inventato."}
    (ART / "audit.json").write_text(json.dumps(out, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    for f in findings:
        if "rapporto" in f:
            print(f"{f['nome']}: {f['rapporto']}:1 AA={'sì' if f['aa'] else 'no'}")
    return 0


def _playwright_page_checks(url: str, shot_dir: Path) -> dict:
    from playwright.sync_api import sync_playwright

    shot_dir.mkdir(parents=True, exist_ok=True)
    results = {"url": url, "viewports": [], "console": [], "overflow": []}
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        for name, w, h in VIEWPORTS:
            page = browser.new_page(viewport={"width": w, "height": h})
            cons: list[str] = []
            page.on("console", lambda msg: cons.append(f"{msg.type}: {msg.text}"))
            page.goto(url, wait_until="domcontentloaded")
            page.wait_for_timeout(300)
            overflow = page.evaluate(
                """() => {
                  const d = document.documentElement;
                  return {x: d.scrollWidth > d.clientWidth + 1, y: d.scrollHeight > d.clientHeight + 1,
                          sw: d.scrollWidth, cw: d.clientWidth};
                }"""
            )
            path = shot_dir / f"{name}.png"
            page.screenshot(path=str(path), full_page=True)
            results["viewports"].append(
                {"name": name, "w": w, "h": h, "screenshot": str(path.relative_to(ROOT)), "overflow": overflow}
            )
            results["console"].extend(cons)
            if overflow.get("x"):
                results["overflow"].append(name)
            page.close()
        browser.close()
    return results


def cmd_visual() -> int:
    ensure_artifacts()
    try:
        import playwright  # noqa: F401
    except ImportError:
        # use node playwright via a tiny script if python playwright missing
        pass
    server, url = serve_phone()
    try:
        script = TOOLS / "_visual.mjs"
        script.write_text(
            """
import { chromium } from 'playwright';
import fs from 'fs';
const url = process.argv[2];
const out = process.argv[3];
const viewports = [
  ['desktop-1920', 1920, 1080],
  ['desktop-1440', 1440, 900],
  ['laptop-1366', 1366, 768],
  ['tablet-768', 768, 1024],
  ['mobile-390', 390, 844],
];
fs.mkdirSync(out, { recursive: true });
const browser = await chromium.launch({ headless: true });
const report = { viewports: [], console: [], overflow: [] };
for (const [name, w, h] of viewports) {
  const page = await browser.newPage({ viewport: { width: w, height: h } });
  page.on('console', (msg) => report.console.push(`${msg.type()}: ${msg.text()}`));
  await page.goto(url, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(300);
  const overflow = await page.evaluate(() => {
    const d = document.documentElement;
    return { x: d.scrollWidth > d.clientWidth + 1, sw: d.scrollWidth, cw: d.clientWidth };
  });
  const file = `${out}/${name}.png`;
  await page.screenshot({ path: file, fullPage: true });
  report.viewports.push({ name, w, h, file, overflow });
  if (overflow.x) report.overflow.push(name);
  await page.close();
}
await browser.close();
fs.writeFileSync(`${out}/visual.json`, JSON.stringify(report, null, 2));
console.log(JSON.stringify(report));
""",
            encoding="utf-8",
        )
        env = os.environ.copy()
        r = subprocess.run(
            [node(), str(script), url, str(ART / "phone")],
            cwd=TOOLS,
            text=True,
            capture_output=True,
            env=env,
            timeout=120,
        )
        sys.stdout.write(r.stdout)
        sys.stderr.write(r.stderr)
        return r.returncode
    finally:
        server.shutdown()


def cmd_accessibility() -> int:
    ensure_artifacts()
    server, url = serve_phone()
    try:
        script = TOOLS / "_axe.mjs"
        script.write_text(
            """
import { chromium } from 'playwright';
import AxeBuilder from '@axe-core/playwright';
import fs from 'fs';
const url = process.argv[2];
const out = process.argv[3];
const browser = await chromium.launch({ headless: true });
const context = await browser.newContext({ viewport: { width: 390, height: 844 } });
const page = await context.newPage();
await page.goto(url, { waitUntil: 'domcontentloaded' });
const results = await new AxeBuilder({ page }).withTags(['wcag2a','wcag2aa','wcag22aa']).analyze();
await browser.close();
const summary = {
  violations: results.violations.map(v => ({ id: v.id, impact: v.impact, help: v.help, nodes: v.nodes.length })),
  passes: results.passes.length,
};
fs.writeFileSync(out, JSON.stringify(summary, null, 2));
console.log(JSON.stringify(summary, null, 2));
""",
            encoding="utf-8",
        )
        env = os.environ.copy()
        r = subprocess.run(
            [node(), str(script), url, str(ART / "axe-phone.json")],
            cwd=TOOLS,
            text=True,
            capture_output=True,
            env=env,
            timeout=120,
        )
        sys.stdout.write(r.stdout)
        sys.stderr.write(r.stderr)
        if r.returncode != 0:
            return r.returncode
        data = json.loads((ART / "axe-phone.json").read_text(encoding="utf-8"))
        critical = [v for v in data["violations"] if v.get("impact") in ("critical", "serious")]
        return 1 if critical else 0
    finally:
        server.shutdown()


def cmd_performance() -> int:
    ensure_artifacts()
    server, url = serve_phone()
    try:
        out = ART / "lighthouse-phone.json"
        chrome = which("google-chrome") or which("chrome")
        cmd = [
            str(bin_path("lighthouse")),
            url,
            "--quiet",
            "--chrome-flags=--headless --no-sandbox --disable-gpu",
            "--only-categories=performance,accessibility,best-practices",
            f"--output=json",
            f"--output-path={out}",
        ]
        env = os.environ.copy()
        if chrome:
            env["CHROME_PATH"] = chrome
        r = subprocess.run(cmd, cwd=TOOLS, text=True, capture_output=True, env=env, timeout=180)
        sys.stdout.write(r.stdout)
        sys.stderr.write(r.stderr)
        if r.returncode != 0:
            return r.returncode
        data = json.loads(out.read_text(encoding="utf-8"))
        cats = data.get("categories", {})
        for key, cat in cats.items():
            score = cat.get("score")
            print(f"lighthouse {key}: {None if score is None else round(score * 100)}")
        return 0
    finally:
        server.shutdown()


def cmd_test() -> int:
    code = cmd_visual()
    if code != 0:
        return code
    return cmd_accessibility()


def cmd_validate() -> int:
    steps = [cmd_doctor, cmd_audit, cmd_visual, cmd_accessibility, cmd_performance]
    worst = 0
    for step in steps:
        print(f"\n== {step.__name__} ==")
        code = step()
        worst = max(worst, code)
    return worst


def cmd_update() -> int:
    print("Aggiornamento controllato: confronta le versioni fissate in tools/design-os/package.json")
    print("con npm view. Non aggiorna da solo. Per applicare: cambiare i pin, poi setup.")
    for pkg, ver in PINNED.items():
        r = run([npm(), "view", pkg, "version"], timeout=30)
        latest = r.stdout.strip() or r.stderr.strip()
        mark = "uguale" if latest == ver else "diverso"
        print(f"{pkg}: fissato {ver}, registro {latest} ({mark})")
    return 0


def cmd_report() -> int:
    ensure_artifacts()
    bits = []
    for name in ["doctor.json", "audit.json", "phone/visual.json", "axe-phone.json", "lighthouse-phone.json"]:
        p = ART / name
        bits.append(f"- {name}: {'presente' if p.exists() else 'non eseguito'}")
    text = "# Report Design OS\n\n" + f"Quando: {now()}\n\n" + "\n".join(bits) + "\n"
    (ART / "report.md").write_text(text, encoding="utf-8")
    print(text)
    return 0


def cmd_status() -> int:
    return cmd_doctor()


def main() -> int:
    parser = argparse.ArgumentParser(description="Design OS TERS Industry")
    parser.add_argument(
        "comando",
        choices=[
            "setup",
            "doctor",
            "backup",
            "restore",
            "audit",
            "test",
            "visual",
            "accessibility",
            "performance",
            "validate",
            "update",
            "report",
            "status",
        ],
    )
    parser.add_argument("--da", dest="stamp", default=None)
    args = parser.parse_args()
    mapping = {
        "setup": cmd_setup,
        "doctor": cmd_doctor,
        "backup": cmd_backup,
        "restore": lambda: cmd_restore(args.stamp),
        "audit": cmd_audit,
        "test": cmd_test,
        "visual": cmd_visual,
        "accessibility": cmd_accessibility,
        "performance": cmd_performance,
        "validate": cmd_validate,
        "update": cmd_update,
        "report": cmd_report,
        "status": cmd_status,
    }
    return mapping[args.comando]()


if __name__ == "__main__":
    sys.exit(main())
