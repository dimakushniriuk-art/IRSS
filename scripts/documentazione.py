#!/usr/bin/env python3
"""Aggiorna e controlla la documentazione delle funzioni TERS Industry.

  python scripts/documentazione.py --aggiorna
  python scripts/documentazione.py --controlla
  python scripts/documentazione.py --controlla --base origin/main
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

RADICE = Path(__file__).resolve().parent.parent
DOC = RADICE / "documentazione"
CATALOGO = DOC / "funzioni.toml"
INDICE = DOC / "README.md"
INIZIO = "<!-- inizio-auto -->"
FINE = "<!-- fine-auto -->"
INIZIO_INDICE = "<!-- inizio-indice -->"
FINE_INDICE = "<!-- fine-indice -->"
IMG = re.compile(r"!\[[^\]]*\]\(([^)]+)\)")
SALTA = {".git", "target", "__pycache__"}


def carica() -> dict:
    with CATALOGO.open("rb") as f:
        return tomllib.load(f)


def file_sotto(percorso: Path) -> list[Path]:
    if percorso.is_file():
        return [percorso]
    if not percorso.is_dir():
        return []
    out: list[Path] = []
    for p in sorted(percorso.rglob("*")):
        if any(parte in SALTA for parte in p.parts):
            continue
        if p.is_file():
            out.append(p)
    return out


def impronta(sorgenti: list[str]) -> str:
    h = hashlib.sha256()
    visti: set[Path] = set()
    for rel in sorgenti:
        for p in file_sotto(RADICE / rel):
            if p in visti:
                continue
            visti.add(p)
            h.update(p.relative_to(RADICE).as_posix().encode())
            h.update(b"\0")
            h.update(p.read_bytes().replace(b"\r\n", b"\n").replace(b"\r", b"\n"))
            h.update(b"\0")
    return h.hexdigest()


def trova_binario(nome: str, cartella: Path | None) -> Path | None:
    candidati = []
    if cartella:
        candidati.append(cartella / nome)
        candidati.append(cartella / f"{nome}.exe")
    for profilo in ("debug", "prova", "release"):
        candidati.append(RADICE / "target" / profilo / nome)
        candidati.append(RADICE / "target" / profilo / f"{nome}.exe")
    for c in candidati:
        if c.is_file() and os.access(c, os.X_OK):
            return c
    return None


def testo_aiuto(programma: Path) -> str:
    try:
        r = subprocess.run(
            [str(programma), "--help"],
            cwd=RADICE,
            capture_output=True,
            text=True,
            timeout=20,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as e:
        return f"(aiuto non letto: {e})"
    testo = (r.stdout or "") + (r.stderr or "")
    testo = testo.replace("\r\n", "\n").strip()
    for prefisso in ("errore: ", "RIFIUTATO: "):
        if testo.startswith(prefisso):
            testo = testo[len(prefisso) :]
    return testo or "(nessun testo di aiuto)"


def aiuto_gia_scritto(testo: str, nome: str) -> str | None:
    marca = f"### Comandi di `{nome}`"
    if marca not in testo or FINE not in testo:
        return None
    dopo = testo.split(marca, 1)[1]
    dopo = dopo.split(FINE, 1)[0]
    if "```" not in dopo:
        return None
    pezzi = dopo.split("```")
    if len(pezzi) < 3:
        return None
    return pezzi[1].strip("\n")


def blocco_auto(funzione: dict, binari: Path | None, testo_attuale: str) -> str:
    sorgenti = funzione["sorgenti"]
    programmi = funzione.get("programmi", [])
    linee = [
        INIZIO,
        "## Aggiornamento automatico",
        "",
        "Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.",
        "Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.",
        "",
        f"- Impronta dei sorgenti: `{impronta(sorgenti)}`",
        "- Sorgenti: " + ", ".join(f"`{s}`" for s in sorgenti),
    ]
    if programmi:
        linee.append("- Programmi: " + ", ".join(f"`{p}`" for p in programmi))
        linee.append("")
        for nome in programmi:
            binario = trova_binario(nome, binari)
            linee.append(f"### Comandi di `{nome}`")
            linee.append("")
            aiuto = testo_aiuto(binario) if binario is not None else aiuto_gia_scritto(testo_attuale, nome)
            if aiuto is None:
                linee.append("Programma non compilato in questa macchina. Compilare e rilanciare `--aggiorna`.")
            else:
                linee.append("```")
                linee.append(aiuto)
                linee.append("```")
            linee.append("")
    linee.append(FINE)
    return "\n".join(linee).rstrip() + "\n"


def sostituisci_blocco(testo: str, nuovo: str) -> str:
    if INIZIO in testo and FINE in testo:
        prima, resto = testo.split(INIZIO, 1)
        _, dopo = resto.split(FINE, 1)
        return prima.rstrip() + "\n\n" + nuovo + dopo.lstrip("\n")
    return testo.rstrip() + "\n\n" + nuovo


def tabella_indice(funzioni: list[dict]) -> str:
    linee = [
        INIZIO_INDICE,
        "| Cartella | Funzione |",
        "|---|---|",
    ]
    for f in funzioni:
        linee.append(f"| [{f['cartella']}]({f['cartella']}/README.md) | {f['titolo']} |")
    linee.append(FINE_INDICE)
    return "\n".join(linee)


def aggiorna_indice(funzioni: list[dict]) -> None:
    testo = INDICE.read_text(encoding="utf-8")
    nuovo = tabella_indice(funzioni)
    if INIZIO_INDICE in testo and FINE_INDICE in testo:
        prima, resto = testo.split(INIZIO_INDICE, 1)
        _, dopo = resto.split(FINE_INDICE, 1)
        testo = prima + nuovo + dopo
    else:
        testo = testo.rstrip() + "\n\n## Funzioni\n\n" + nuovo + "\n"
    INDICE.write_text(testo, encoding="utf-8")


def aggiorna(binari: Path | None) -> int:
    catalogo = carica()
    funzioni = catalogo["funzione"]
    aggiorna_indice(funzioni)
    for f in funzioni:
        readme = DOC / f["cartella"] / "README.md"
        if not readme.is_file():
            print(f"manca {readme.relative_to(RADICE)}", file=sys.stderr)
            return 1
        testo = readme.read_text(encoding="utf-8")
        readme.write_text(sostituisci_blocco(testo, blocco_auto(f, binari, testo)), encoding="utf-8")
        print(f"aggiornata {f['cartella']}")
    print("indice aggiornato")
    return 0


def crate_del_workspace() -> set[str]:
    crates = RADICE / "crates"
    return {f"crates/{p.name}" for p in crates.iterdir() if (p / "Cargo.toml").is_file()}


def git_cambiati(base: str) -> set[str]:
    r = subprocess.run(
        ["git", "diff", "--name-only", f"{base}...HEAD"],
        cwd=RADICE,
        capture_output=True,
        text=True,
        check=False,
    )
    if r.returncode != 0:
        r = subprocess.run(
            ["git", "diff", "--name-only", base],
            cwd=RADICE,
            capture_output=True,
            text=True,
            check=False,
        )
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip() or f"git diff {base} non riuscito")
    return {linea.strip() for linea in r.stdout.splitlines() if linea.strip()}


def tocca(percorso: str, cambiati: set[str]) -> bool:
    pref = percorso.rstrip("/") + "/"
    return any(c == percorso or c.startswith(pref) for c in cambiati)


def controlla(base: str | None) -> int:
    errori: list[str] = []
    catalogo = carica()
    funzioni = catalogo["funzione"]
    esclusi = set(catalogo.get("esclusi", []))
    cartelle = [f["cartella"] for f in funzioni]
    if len(cartelle) != len(set(cartelle)):
        errori.append("cartelle duplicate in funzioni.toml")

    viste = set()
    for f in funzioni:
        viste.update(s for s in f["sorgenti"] if s.startswith("crates/"))
        cartella = DOC / f["cartella"]
        readme = cartella / "README.md"
        if not cartella.is_dir():
            errori.append(f"manca la cartella documentazione/{f['cartella']}")
            continue
        if not readme.is_file():
            errori.append(f"manca documentazione/{f['cartella']}/README.md")
            continue
        png = list(cartella.glob("*.png"))
        if not png:
            errori.append(f"documentazione/{f['cartella']} non ha schermate PNG")
        testo = readme.read_text(encoding="utf-8")
        if INIZIO not in testo or FINE not in testo:
            errori.append(f"documentazione/{f['cartella']}/README.md senza blocco automatico")
        else:
            attesa = impronta(f["sorgenti"])
            if f"`{attesa}`" not in testo:
                errori.append(
                    f"documentazione/{f['cartella']} non è aggiornata: "
                    "lanciare python scripts/documentazione.py --aggiorna"
                )
        for rel in IMG.findall(testo):
            if rel.startswith("http"):
                continue
            if not (cartella / rel).is_file():
                errori.append(f"immagine mancante: documentazione/{f['cartella']}/{rel}")

    indice = INDICE.read_text(encoding="utf-8")
    for f in funzioni:
        if f"{f['cartella']}/README.md" not in indice:
            errori.append(f"indice senza {f['cartella']}")

    for crate in sorted(crate_del_workspace() - esclusi):
        if not any(s == crate or s.startswith(crate + "/") for s in viste):
            errori.append(f"{crate} non è collegato a nessuna funzione in funzioni.toml")

    if base:
        try:
            cambiati = git_cambiati(base)
        except RuntimeError as e:
            errori.append(str(e))
            cambiati = set()
        for f in funzioni:
            if any(tocca(s, cambiati) for s in f["sorgenti"]):
                if not tocca(f"documentazione/{f['cartella']}", cambiati):
                    errori.append(
                        f"i sorgenti di {f['cartella']} sono cambiati: "
                        "aggiornare quella cartella ( --aggiorna e revisione di testo e schermate )"
                    )

    if errori:
        print("Documentazione non allineata:", file=sys.stderr)
        for e in errori:
            print(f"- {e}", file=sys.stderr)
        return 1
    print(f"Documentazione allineata: {len(funzioni)} funzioni.")
    return 0


def main() -> int:
    p = argparse.ArgumentParser(description="Documentazione delle funzioni TERS Industry")
    p.add_argument("--aggiorna", action="store_true")
    p.add_argument("--controlla", action="store_true")
    p.add_argument("--base", help="ramo o commit di confronto, per esempio origin/main")
    p.add_argument("--binari", type=Path, help="cartella dei programmi compilati")
    args = p.parse_args()
    if not args.aggiorna and not args.controlla:
        p.error("serve --aggiorna oppure --controlla")
    if args.aggiorna:
        codice = aggiorna(args.binari)
        if codice != 0:
            return codice
    if args.controlla:
        return controlla(args.base)
    return 0


if __name__ == "__main__":
    sys.exit(main())
