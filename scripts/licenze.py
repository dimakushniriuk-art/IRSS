#!/usr/bin/env python3
"""Licenze e componenti di TERS Industry, letti da Cargo.lock con `cargo metadata`.

  licenze.py                 controlla: ogni libreria deve avere una licenza ammessa
  licenze.py --scrivi DIR    controlla e scrive in DIR
                               LICENZE-TERZI.txt     testi delle licenze da consegnare
                               componenti.cdx.json   elenco dei componenti (CycloneDX 1.5)
  licenze.py --prova         prova il controllo stesso
"""
import hashlib
import json
import pathlib
import re
import subprocess
import sys

# Licenze permissive: si possono usare in un programma proprietario.
AMMESSE = {
    "MIT", "MIT-0", "Apache-2.0", "BSD-1-Clause", "BSD-2-Clause", "BSD-3-Clause",
    "0BSD", "ISC", "Zlib", "Unicode-3.0", "BSL-1.0", "CC0-1.0", "Unlicense",
}
# Solo il programma per Windows a 64 bit arriva al cliente.
BERSAGLIO = "x86_64-pc-windows-msvc"
FILE_LICENZA = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense)", re.I)


def ammessa(testo):
    """Vero se l'espressione SPDX si soddisfa con sole licenze ammesse."""
    testo = testo.replace("/", " OR ")
    pezzi = re.findall(r"\(|\)|\bAND\b|\bOR\b|\bWITH\b|[A-Za-z0-9.+-]+", testo)

    def oppure(i):
        ok, i = insieme(i)
        while i < len(pezzi) and pezzi[i] == "OR":
            altro, i = insieme(i + 1)
            ok = ok or altro
        return ok, i

    def insieme(i):
        ok, i = uno(i)
        while i < len(pezzi) and pezzi[i] == "AND":
            altro, i = uno(i + 1)
            ok = ok and altro
        return ok, i

    def uno(i):
        if pezzi[i] == "(":
            ok, i = oppure(i + 1)
            return ok, i + 1
        nome, i = pezzi[i], i + 1
        if i < len(pezzi) and pezzi[i] == "WITH":
            i += 2  # Un'eccezione aggiunge permessi, non li toglie.
        return nome in AMMESSE, i

    if not pezzi:
        return False
    try:
        ok, fine = oppure(0)
    except IndexError:
        return False
    return ok and fine == len(pezzi)


def pacchetti():
    """Librerie di terzi che entrano davvero nei programmi (niente sole prove)."""
    m = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked",
         "--features", "ters-industry-technician/lettore",
         "--filter-platform", BERSAGLIO],
        check=True, capture_output=True, text=True, encoding="utf-8").stdout)
    per_id = {p["id"]: p for p in m["packages"]}
    nodi = {n["id"]: n for n in m["resolve"]["nodes"]}
    da_vedere, visti = list(m["workspace_members"]), set()
    while da_vedere:
        i = da_vedere.pop()
        if i in visti:
            continue
        visti.add(i)
        for d in nodi[i]["deps"]:
            if any(k["kind"] != "dev" for k in d["dep_kinds"]):
                da_vedere.append(d["pkg"])
    terzi = [per_id[i] for i in visti if per_id[i]["source"]]
    return sorted(terzi, key=lambda p: (p["name"], p["version"]))


def scrivi(terzi, dove):
    dove.mkdir(parents=True, exist_ok=True)
    testi, senza = {}, []
    for p in terzi:
        cartella = pathlib.Path(p["manifest_path"]).parent
        trovati = [f for f in sorted(cartella.iterdir())
                   if f.is_file() and FILE_LICENZA.match(f.name)]
        nome = f"{p['name']} {p['version']} ({p['license']})"
        if not trovati:
            senza.append(f"{nome}\n    {p['repository'] or ''}")
        for f in trovati:
            t = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            testi.setdefault(hashlib.sha256(t.encode()).hexdigest(), (t, []))[1].append(nome)
    righe = ["TERS Industry: librerie di terzi e loro licenze", "",
             f"{len(terzi)} librerie. Ogni testo vale per le librerie elencate sopra di esso."]
    if senza:
        righe += ["", "Senza un file di licenza nel pacchetto, vale la licenza indicata:",
                  *("  " + s for s in senza)]
    for t, nomi in sorted(testi.values(), key=lambda v: v[1]):
        righe += ["", "=" * 78, *sorted(set(nomi)), "-" * 78, t]
    (dove / "LICENZE-TERZI.txt").write_text("\n".join(righe) + "\n", encoding="utf-8", newline="\n")
    cdx = {
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"component": {"type": "application", "name": "TERS Industry"}},
        "components": [{
            "type": "library", "name": p["name"], "version": p["version"],
            "purl": f"pkg:cargo/{p['name']}@{p['version']}",
            "licenses": [{"expression": p["license"].replace("/", " OR ")}],
        } for p in terzi],
    }
    (dove / "componenti.cdx.json").write_text(
        json.dumps(cdx, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
    print(f"Scritti {len(testi)} testi di licenza e {len(terzi)} componenti in {dove}")


def prova():
    for si in ("MIT", "MIT/Apache-2.0", "MIT OR GPL-3.0-only", "(MIT OR Apache-2.0) AND ISC",
               "Apache-2.0 WITH LLVM-exception"):
        assert ammessa(si), si
    for no in ("", "GPL-3.0-only", "MIT AND GPL-2.0-only", "AGPL-3.0", "LGPL-2.1-or-later",
               "MIT AND (", "SSPL-1.0", "GPL-2.0 WITH Classpath-exception-2.0"):
        assert not ammessa(no), no
    print("Controllo delle licenze: prova riuscita.")


def main():
    if "--prova" in sys.argv:
        return prova()
    terzi = pacchetti()
    cattive = [p for p in terzi if not ammessa(p["license"] or "")]
    for p in cattive:
        print(f"licenza non ammessa: {p['name']} {p['version']}: {p['license']}")
    if cattive:
        sys.exit(1)
    print(f"Licenze ammesse: {len(terzi)} librerie.")
    if "--scrivi" in sys.argv:
        scrivi(terzi, pathlib.Path(sys.argv[sys.argv.index("--scrivi") + 1]))


if __name__ == "__main__":
    main()
