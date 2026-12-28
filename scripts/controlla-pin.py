#!/usr/bin/env python3
"""Fallisce se nei file tracciati torna un PIN fisso.

Non stampa il valore trovato: solo file e riga.
Il repository e' pubblico: questo controllo non contiene PIN.
"""

from __future__ import annotations

import argparse
import re
import secrets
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

# Contesto PIN vicino a 4-8 cifre, assegnazioni, e argomenti --pin.
SCHEMI = [
    re.compile(
        r"--pin(?:-cliente|-tecnico|-riserva)?['\"]?\s*(?:=|,|:|\s)\s*['\"]?\d{4,8}\b",
        re.I,
    ),
    re.compile(r"\$Pin\w*\s*=\s*['\"]\d{4,8}['\"]", re.I),
    re.compile(
        r"\bset\s+\"?PIN[A-Z0-9_]*\s*=\s*['\"]?\d{4,8}\b",
        re.I,
    ),
    re.compile(
        r"\b(?:const|let|static)\s+pin[_a-z0-9]*\s*(?::\s*&str)?\s*=\s*['\"]\d{4,8}['\"]",
        re.I,
    ),
    re.compile(r"\bPIN[A-Z0-9_]*\s*=\s*['\"]?\d{4,8}\b", re.I),
    re.compile(r"(?<![\w-])PIN(?![\w-])[^\n]{0,48}(?<![\w.-])\d{4,8}(?![\w-])"),
]
CHIAMATA_CHIAVE = re.compile(r"\b(?:provision|open_key|open)\s*\(", re.I)
CIFRE_TRA_VIRGOLETTE = re.compile(r"""['"]\d{4,8}['"]""")


def riga_ha_pin_fisso(riga: str) -> bool:
    if any(schema.search(riga) for schema in SCHEMI):
        return True
    for trovata in CHIAMATA_CHIAVE.finditer(riga):
        if CIFRE_TRA_VIRGOLETTE.search(riga[trovata.end() :]):
            return True
    return False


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


def controlla_repository() -> int:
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
            if riga_ha_pin_fisso(riga):
                trovati.append(f"{rel}:{n}")
                break
    if trovati:
        print("PIN fisso trovato (valore non stampato):")
        for voce in trovati:
            print(f"  {voce}")
        return 1
    print("Nessun PIN fisso nei file del repository.")
    return 0


def cifre_prova() -> str:
    return f"{secrets.randbelow(900000) + 100000}"


def prova_schemi() -> int:
    n = cifre_prova()
    casi_positivi = [
        ("bat", f'set PIN_CLIENTE={n}'),
        ("bat-virgolette", f'set "PIN_TECNICO={n}"'),
        ("rust-let", f'let pin = "{n}";'),
        ("powershell", f'@("--pin", "{n}")'),
        ("open-annidata", f'open(&b.join(usb), "{n}")'),
    ]
    casi_negativi = [
        'pub const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";',
        "ascolta = 127.0.0.1:4433",
        "oggi = 2026-12-28",
        'prepara-chiavetta --usb DIR --seriale S --pin P',
        "--pin $PIN_CLIENTE --macchina MAC-0001",
        "emetti-macchina --pin !PIN_CLIENTE! --macchina MAC-0001",
        "--seriale SIM-0001",
        'set "PIN_CLIENTE="',
        "$PIN_CLIENTE='<PIN generato>'",
        "let pin = pin_prova();",
        "open(&usb, &pin)",
        '@("--pin", $PinCliente)',
        "Enter the key PIN.",
    ]
    errori: list[str] = []
    for nome, riga in casi_positivi:
        if not riga_ha_pin_fisso(riga):
            errori.append(f"schema non trovato: {nome}")
    for riga in casi_negativi:
        if riga_ha_pin_fisso(riga):
            errori.append("falso positivo su alfabeto o numero normale")
            break
    if errori:
        print("Prove del controllo PIN non riuscite:")
        for voce in errori:
            print(f"  {voce}")
        return 1
    print("Prove del controllo PIN riuscite.")
    return 0


def main() -> int:
    p = argparse.ArgumentParser(description="Controlla che non torni un PIN fisso.")
    p.add_argument("--prova", action="store_true", help="esegue le prove degli schemi")
    args = p.parse_args()
    if args.prova:
        return prova_schemi()
    return controlla_repository()


if __name__ == "__main__":
    sys.exit(main())
