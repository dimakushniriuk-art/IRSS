#!/usr/bin/env python3
"""Difetti noti delle librerie: confronta Cargo.lock con l'elenco pubblico RustSec.

  git clone --depth 1 https://github.com/rustsec/advisory-db CARTELLA
  python scripts/difetti-noti.py CARTELLA [--lock Cargo.lock]

Esce con errore se una versione usata ha un difetto noto. Le librerie non più
curate si elencano soltanto. Le eccezioni vanno in ECCEZIONI, con il motivo.
"""

import re
import sys
import tomllib
from pathlib import Path

RADICE = Path(__file__).resolve().parent.parent
ECCEZIONI: dict[str, str] = {}


def versione(v: str) -> tuple:
    v = v.split("+")[0]
    base, _, pre = v.partition("-")
    n = [int(x) for x in base.split(".")]
    n += [0] * (3 - len(n))
    # Una versione di prova viene prima di quella definitiva.
    p = tuple((0, int(x), "") if x.isdigit() else (1, 0, x) for x in pre.split(".")) if pre else ()
    return (*n, 0 if pre else 1, p)


def rispetta(v: str, regola: str) -> bool:
    x = versione(v)
    for parte in regola.split(","):
        m = re.fullmatch(r"\s*(>=|<=|>|<|=|\^|~)?\s*([0-9][^\s]*)\s*", parte)
        if not m:
            raise ValueError(f"regola non letta: {regola!r}")
        op, testo = m[1] or "^", m[2]
        y = versione(testo)
        if op == "^":
            alto = (y[0] + 1, 0, 0) if y[0] else (0, y[1] + 1, 0) if y[1] else (0, 0, y[2] + 1)
            ok = x >= y and x[:3] < alto
        elif op == "~":
            ok = x >= y and x[:3] < (y[0], y[1] + 1, 0)
        else:
            ok = {">=": x >= y, "<=": x <= y, ">": x > y, "<": x < y, "=": x == y}[op]
        if not ok:
            return False
    return True


def avvisi(db: Path, nome: str):
    for f in sorted((db / "crates" / nome).glob("*.md")):
        m = re.match(r"```toml\n(.*?)\n```", f.read_text(encoding="utf-8"), re.S)
        if not m:
            raise ValueError(f"avviso non letto: {f}")
        yield tomllib.loads(m[1])


def main() -> int:
    argomenti = sys.argv[1:]
    lock = RADICE / "Cargo.lock"
    if "--lock" in argomenti:
        i = argomenti.index("--lock")
        lock = Path(argomenti[i + 1])
        del argomenti[i : i + 2]
    if len(argomenti) != 1 or not (Path(argomenti[0]) / "crates").is_dir():
        print(__doc__)
        return 2
    db = Path(argomenti[0])
    pacchetti = tomllib.loads(lock.read_text(encoding="utf-8"))["package"]
    esterni = [p for p in pacchetti if "source" in p]
    difetti = 0
    for p in esterni:
        for a in avvisi(db, p["name"]):
            adv, ver = a["advisory"], a.get("versions", {})
            if "withdrawn" in adv:
                continue
            sane = ver.get("patched", []) + ver.get("unaffected", [])
            if any(rispetta(p["version"], r) for r in sane):
                continue
            riga = f"{p['name']} {p['version']}: {adv['id']}"
            if "informational" in adv and adv["informational"] != "unsound":
                print(f"da tenere d'occhio  {riga} ({adv['informational']})")
            elif adv["id"] in ECCEZIONI:
                print(f"eccezione  {riga}: {ECCEZIONI[adv['id']]}")
            else:
                print(f"DIFETTO NOTO  {riga}, corretto in {', '.join(ver.get('patched', [])) or 'nessuna versione'}")
                difetti += 1
    print(f"Difetti noti: {difetti} su {len(esterni)} librerie.")
    return 1 if difetti else 0


if __name__ == "__main__":
    sys.exit(main())
