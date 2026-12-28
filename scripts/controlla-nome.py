#!/usr/bin/env python3
"""Fallisce se IRSS compare fuori dalle eccezioni o se un testo visibile dice TERS senza Industry."""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

RADICE = Path(__file__).resolve().parent.parent
ELENCO = RADICE / "docs" / "eccezioni-irss.md"
SALTA_DIR = {".git", "target", ".cursor", "node_modules", "__pycache__"}

IRSS = re.compile(r"IRSS|irss")
PREF = re.compile(r"IRSS[1J]-|irss1-", re.IGNORECASE)
URL_VECCHIA = "github.com/dimakushniriuk-art/IRSS"
TERS = re.compile(r"\bTERS\b")
TERS_OK = re.compile(
    r"\bTERS(?: Industry|-Industry|-INDUSTRY| Design System)\b"
)
VISIBILI = re.compile(
    r"crates/(?:ui-client|ui-tech|ui-common|server|phone)/.*\.(?:rs|html)$"
    r"|scripts/.*\.(?:bat|txt)$"
    r"|crates/phone/web/telefono\.html$"
)


def file_eccezione() -> set[str]:
    testi = ELENCO.read_text(encoding="utf-8")
    out: set[str] = {"docs/eccezioni-irss.md"}
    for riga in testi.splitlines():
        riga = riga.strip()
        if riga.startswith("- `") and riga.endswith("`"):
            out.add(riga[3:-1])
    return out


def tracciati() -> list[str]:
    p = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=RADICE,
        check=True,
        capture_output=True,
    )
    return [x.replace("\\", "/") for x in p.stdout.decode().split("\0") if x]


def pulisci(testo: str) -> str:
    testo = testo.replace(URL_VECCHIA, "")
    testo = PREF.sub("", testo)
    return testo


def ters_senza_industry(testo: str) -> list[str]:
    resti = []
    for m in TERS.finditer(testo):
        if TERS_OK.match(testo, m.start()):
            continue
        riga = testo.count("\n", 0, m.start()) + 1
        resti.append(f"riga {riga}")
    return resti


def main() -> int:
    if not ELENCO.is_file():
        print("manca docs/eccezioni-irss.md", file=sys.stderr)
        return 1
    eccezioni = file_eccezione()
    errori: list[str] = []
    for rel in tracciati():
        parti = set(Path(rel).parts)
        if parti & SALTA_DIR:
            continue
        p = RADICE / rel
        try:
            raw = p.read_bytes()
        except OSError:
            continue
        if b"\0" in raw:
            continue
        try:
            testo = raw.decode("utf-8")
        except UnicodeDecodeError:
            continue
        if rel not in eccezioni:
            rimasto = pulisci(testo)
            if IRSS.search(rimasto):
                n = len(IRSS.findall(rimasto))
                errori.append(f"{rel}: IRSS fuori dalle eccezioni ({n})")
        if VISIBILI.search(rel.replace("\\", "/")):
            visibile = "\n".join(
                riga
                for riga in testo.splitlines()
                if not riga.lstrip().startswith("//") and not riga.lstrip().startswith("rem ")
            )
            cattivi = ters_senza_industry(visibile)
            if cattivi:
                errori.append(f"{rel}: TERS senza Industry ({', '.join(cattivi[:8])})")
    if errori:
        print("controllo nome fallito:", file=sys.stderr)
        for e in errori:
            print(f"  {e}", file=sys.stderr)
        return 1
    print("controllo nome: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
