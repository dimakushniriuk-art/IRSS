#!/usr/bin/env python3
"""Fallisce se nei file tracciati torna un PIN fisso.

Non stampa il valore trovato: solo file e riga.
Il repository e' pubblico: questo controllo non contiene PIN.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

RADICE = Path(__file__).resolve().parent.parent
SALTA_SUFFISSO = {
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".webp",
    ".ico",
    ".webm",
    ".woff",
    ".woff2",
    ".ttf",
    ".otf",
    ".zip",
    ".exe",
    ".dll",
    ".pdb",
    ".bin",
}

# Contesto PIN / --pin vicino a 4-8 cifre, oppure assegnazione di cifre a una variabile PIN.
SCHEMI = [
    re.compile(
        r"--pin(?:-cliente|-tecnico|-riserva)?(?:=|\s+)['\"]?\d{4,8}\b",
        re.I,
    ),
    re.compile(r"\$Pin\w*\s*=\s*['\"]\d{4,8}['\"]", re.I),
    re.compile(
        r"\b(?:const|let|static)\s+PIN[_A-Z0-9]*\s*(?::\s*&str)?\s*=\s*['\"]\d{4,8}['\"]"
    ),
    re.compile(r"(?<![\w-])PIN(?![\w-])[^\n]{0,48}\d{4,8}"),
    re.compile(
        r"""(?:provision|open(?:_key)?)\s*\([^)]*['"]\d{4,8}['"]""",
        re.I,
    ),
]


def file_da_controllare() -> list[str]:
    tracciati = subprocess.check_output(["git", "ls-files", "-z"], cwd=RADICE)
    nuovi = subprocess.check_output(
        ["git", "ls-files", "-z", "--others", "--exclude-standard"], cwd=RADICE
    )
    visti: list[str] = []
    for blocco in (tracciati, nuovi):
        for p in blocco.split(b"\0"):
            if not p:
                continue
            rel = p.decode("utf-8")
            if rel not in visti:
                visti.append(rel)
    return visti


def main() -> int:
    trovati: list[str] = []
    for rel in file_da_controllare():
        path = RADICE / rel
        if path.suffix.lower() in SALTA_SUFFISSO:
            continue
        try:
            testo = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        for n, riga in enumerate(testo.splitlines(), 1):
            if any(schema.search(riga) for schema in SCHEMI):
                trovati.append(f"{rel}:{n}")
                break
    if trovati:
        print("PIN fisso trovato (valore non stampato):")
        for voce in trovati:
            print(f"  {voce}")
        return 1
    print("Nessun PIN fisso nei file del repository.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
