#!/usr/bin/env python3
"""Controlla che ogni prova citata in docs/accettazione.md esista nel codice."""

import re
import sys
from pathlib import Path

RADICE = Path(__file__).resolve().parent.parent


def main() -> int:
    elenco = (RADICE / "docs" / "accettazione.md").read_text(encoding="utf-8")
    righe = [r for r in elenco.splitlines() if re.match(r"\| A\d+ \|", r)]
    esistenti: set[str] = set()
    for f in (RADICE / "crates").rglob("*.rs"):
        esistenti.update(re.findall(r"\bfn ([a-z0-9_]+)\(", f.read_text(encoding="utf-8")))
    errori = 0
    citate = 0
    for r in righe:
        prove = [p for p in re.findall(r"`([a-z0-9_]+)`", r.split("|")[3]) if "_" in p]
        citate += len(prove)
        numero = r.split("|")[1].strip()
        if not prove:
            print(f"{numero}: nessuna prova")
            errori += 1
        for p in prove:
            if p not in esistenti:
                print(f"{numero}: manca la prova {p}")
                errori += 1
    if errori or not righe:
        return 1
    print(f"Accettazione: {len(righe)} garanzie, {citate} prove citate, tutte presenti.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
