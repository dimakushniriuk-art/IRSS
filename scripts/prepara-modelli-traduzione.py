#!/usr/bin/env python3
"""TERS Industry - prepara i modelli di traduzione OPUS-MT per il PC del tecnico.

Uso:
    pip install numpy sentencepiece safetensors huggingface_hub
    python prepara-modelli-traduzione.py CARTELLA [it-en en-it ...]
    python prepara-modelli-traduzione.py --controlla [coppie...]

Per ogni coppia scarica il modello OPUS-MT indicato in MODELLI (revisione registrata),
usa SOLO pesi in formato safetensors (mai file pickle di PyTorch, che possono
eseguire codice), li salva in float16, il vocabolario in vocab.ters-industry.json, la
configurazione ridotta, l'attribuzione e il manifesto SHA-256. TERS Industry rifiuta un
modello se un file non corrisponde al manifesto.

Serve solo a chi prepara i modelli (rete e Python); il PC del tecnico usa
soltanto i file prodotti, senza rete.
"""

import hashlib
import json
import os
import struct
import sys

# Lingue della chat (come ters_industry_translate::LANGS). Ogni lingua ha un modello
# verso l'inglese e uno dall'inglese; TERS Industry passa dall'inglese quando manca un
# modello diretto. Alcuni modelli hanno più lingue di arrivo e vogliono in
# testa il simbolo della lingua (">>pol<<"): è scritto qui e TERS Industry lo aggiunge.
LINGUE = ["it", "de", "fr", "es", "pt", "pl", "ro", "nl", "ru", "uk", "tr", "zh", "hi", "sw"]
# Arabo: modelli pronti (en-ar, ar-en) ma lingua non ancora nella chat, finché
# la finestra non mostra bene il testo misto da destra a sinistra.

# coppia -> (modello su Hugging Face, simbolo della lingua di arrivo o None)
MODELLI = {
    # Dirette tra italiano e le altre lingue della prima versione.
    "it-de": ("Helsinki-NLP/opus-mt-it-de", None),
    "de-it": ("Helsinki-NLP/opus-mt-de-it", None),
    "it-fr": ("Helsinki-NLP/opus-mt-it-fr", None),
    # fr-it non esiste: si passa dall'inglese.
    "it-es": ("Helsinki-NLP/opus-mt-it-es", None),
    "es-it": ("Helsinki-NLP/opus-mt-es-it", None),
    # Dall'inglese.
    "en-it": ("Helsinki-NLP/opus-mt-en-it", None),
    "en-de": ("Helsinki-NLP/opus-mt-en-de", None),
    "en-fr": ("Helsinki-NLP/opus-mt-en-fr", None),
    "en-es": ("Helsinki-NLP/opus-mt-en-es", None),
    "en-pt": ("Helsinki-NLP/opus-mt-tc-big-en-pt", ">>por<<"),
    "en-pl": ("Helsinki-NLP/opus-mt-en-zlw", ">>pol<<"),
    "en-ro": ("Helsinki-NLP/opus-mt-en-ro", None),
    "en-nl": ("Helsinki-NLP/opus-mt-en-nl", None),
    "en-ru": ("Helsinki-NLP/opus-mt-en-ru", None),
    "en-uk": ("Helsinki-NLP/opus-mt-en-uk", None),
    "en-tr": ("Helsinki-NLP/opus-mt-tc-big-en-tr", None),
    "en-ar": ("Helsinki-NLP/opus-mt-en-ar", ">>ara<<"),
    "en-zh": ("Helsinki-NLP/opus-mt-en-zh", ">>cmn_Hans<<"),
    "en-hi": ("Helsinki-NLP/opus-mt-en-hi", None),
    "en-sw": ("Helsinki-NLP/opus-mt-en-sw", None),
    # Verso l'inglese (i modelli con più lingue di partenza non vogliono simboli).
    "it-en": ("Helsinki-NLP/opus-mt-it-en", None),
    "de-en": ("Helsinki-NLP/opus-mt-de-en", None),
    "fr-en": ("Helsinki-NLP/opus-mt-fr-en", None),
    "es-en": ("Helsinki-NLP/opus-mt-es-en", None),
    "pt-en": ("Helsinki-NLP/opus-mt-ROMANCE-en", None),
    "pl-en": ("Helsinki-NLP/opus-mt-pl-en", None),
    "ro-en": ("Helsinki-NLP/opus-mt-ROMANCE-en", None),
    "nl-en": ("Helsinki-NLP/opus-mt-nl-en", None),
    "ru-en": ("Helsinki-NLP/opus-mt-ru-en", None),
    "uk-en": ("Helsinki-NLP/opus-mt-uk-en", None),
    "tr-en": ("Helsinki-NLP/opus-mt-tr-en", None),
    "ar-en": ("Helsinki-NLP/opus-mt-ar-en", None),
    "zh-en": ("Helsinki-NLP/opus-mt-zh-en", None),
    "hi-en": ("Helsinki-NLP/opus-mt-hi-en", None),
    # Swahili del Congo: non esiste un modello sw-en; da valutare su testi veri.
    "sw-en": ("Helsinki-NLP/opus-mt-swc-en", None),
}
COPPIE = list(MODELLI)
assert all(f"{l}-en" in MODELLI and f"en-{l}" in MODELLI for l in LINGUE)
CAMPI = [
    "vocab_size", "decoder_vocab_size", "max_position_embeddings",
    "encoder_layers", "encoder_ffn_dim", "encoder_attention_heads",
    "decoder_layers", "decoder_ffn_dim", "decoder_attention_heads",
    "use_cache", "is_encoder_decoder", "activation_function", "d_model",
    "decoder_start_token_id", "scale_embedding", "pad_token_id",
    "eos_token_id", "forced_eos_token_id", "share_encoder_decoder_embeddings",
]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for blocco in iter(lambda: f.read(1 << 20), b""):
            h.update(blocco)
    return h.hexdigest()


def revisione_safetensors(api, nome):
    """Revisione con model.safetensors: la principale o quella della richiesta
    di conversione automatica (SFconvertbot) di Hugging Face."""
    principale = api.model_info(nome).sha
    if "model.safetensors" in api.list_repo_files(nome, revision=principale):
        return principale, "principale"
    refs = api.list_repo_refs(nome, include_pull_requests=True)
    for pr in refs.pull_requests or []:
        if "model.safetensors" in api.list_repo_files(nome, revision=pr.ref):
            return pr.target_commit, f"conversione safetensors {pr.ref}"
    sys.exit(f"{nome}: nessuna revisione con model.safetensors")


def controlla_simbolo(api, nome, rev, simbolo):
    """Il simbolo della lingua di arrivo c'è se e solo se il modello lo chiede,
    ed è nel suo vocabolario."""
    from huggingface_hub import hf_hub_download

    try:
        with open(hf_hub_download(nome, "README.md", revision=rev), encoding="utf-8") as f:
            scheda = f.read().lower()
    except Exception:  # noqa: BLE001 - scheda mancante: decide il vocabolario
        scheda = ""
    richiesto = "language token is required" in scheda
    if richiesto and not simbolo:
        sys.exit(f"{nome}: il modello vuole il simbolo della lingua di arrivo (>>xxx<<)")
    if simbolo:
        with open(hf_hub_download(nome, "vocab.json", revision=rev), encoding="utf-8") as f:
            if simbolo not in json.load(f):
                sys.exit(f"{nome}: simbolo {simbolo} non nel vocabolario")


def controlla(coppia):
    """Solo controlli (niente pesi): modello, safetensors, simbolo."""
    from huggingface_hub import HfApi

    api = HfApi()
    nome, simbolo = MODELLI[coppia]
    rev, origine = revisione_safetensors(api, nome)
    controlla_simbolo(api, nome, rev, simbolo)
    print(f"{coppia}: {nome} @ {rev[:10]} ({origine}) simbolo={simbolo}")


def prepara(coppia, radice):
    import numpy as np
    import sentencepiece as spm
    from huggingface_hub import HfApi, hf_hub_download
    from safetensors.numpy import load_file, save_file

    api = HfApi()
    nome, simbolo = MODELLI[coppia]
    info = api.model_info(nome)
    rev, origine = revisione_safetensors(api, nome)
    controlla_simbolo(api, nome, rev, simbolo)
    licenza = getattr(info.card_data, "license", None) if info.card_data else None
    licenza = licenza or "CC-BY-4.0 (progetto OPUS-MT)"
    dest = os.path.join(radice, coppia)
    os.makedirs(dest, exist_ok=True)

    # Configurazione: solo i campi letti da TERS Industry, con i valori predefiniti.
    with open(hf_hub_download(nome, "config.json", revision=rev), encoding="utf-8") as f:
        c = json.load(f)
    c.setdefault("decoder_vocab_size", c["vocab_size"])
    c.setdefault("use_cache", True)
    c.setdefault("is_encoder_decoder", True)
    c.setdefault("forced_eos_token_id", c["eos_token_id"])
    c.setdefault("share_encoder_decoder_embeddings", True)
    c.setdefault("decoder_start_token_id", c["pad_token_id"])
    conf = {k: c[k] for k in CAMPI}
    with open(os.path.join(dest, "config.json"), "w", encoding="utf-8") as f:
        json.dump(conf, f, indent=1)

    # Pesi in float16 (metà spazio); TERS Industry calcola in float32.
    originali = load_file(hf_hub_download(nome, "model.safetensors", revision=rev))
    pesi = {
        k: np.ascontiguousarray(v.astype(np.float16))
        for k, v in originali.items()
        if not k.endswith("embed_positions.weight") and k != "lm_head.weight"
    }
    # Alcune conversioni Hugging Face non hanno model.shared.weight e tengono
    # solo model.decoder.embed_tokens.weight. Candle (Marian) legge shared.
    if "model.shared.weight" not in pesi:
        sorgente = None
        for chiave in (
            "model.encoder.embed_tokens.weight",
            "model.decoder.embed_tokens.weight",
        ):
            if chiave in originali:
                sorgente = originali[chiave]
                break
        if sorgente is None:
            sys.exit(f"{nome}: manca model.shared.weight e gli embedding")
        pesi["model.shared.weight"] = np.ascontiguousarray(sorgente.astype(np.float16))
    pesi.pop("model.encoder.embed_tokens.weight", None)
    pesi.pop("model.decoder.embed_tokens.weight", None)
    save_file(pesi, os.path.join(dest, "model.safetensors"))

    # Vocabolario: pezzi SentencePiece della lingua di partenza + id comuni.
    sp = spm.SentencePieceProcessor(
        model_file=hf_hub_download(nome, "source.spm", revision=rev)
    )
    pezzi = [[sp.id_to_piece(i), sp.get_score(i)] for i in range(sp.get_piece_size())]
    with open(hf_hub_download(nome, "vocab.json", revision=rev), encoding="utf-8") as f:
        vocab = json.load(f)
    with open(os.path.join(dest, "vocab.ters-industry.json"), "w", encoding="utf-8") as f:
        dati = {"source": pezzi, "vocab": vocab}
        if simbolo:
            dati["prefix"] = simbolo
        json.dump(dati, f, ensure_ascii=False)

    with open(os.path.join(dest, "ATTRIBUZIONE.txt"), "w", encoding="utf-8") as f:
        f.write(
            f"Modello di traduzione {nome} (OPUS-MT, Helsinki-NLP, Università di Helsinki).\n"
            f"Autori: Jörg Tiedemann, Santhosh Thottingal e altri - progetto OPUS-MT.\n"
            f"Licenza: {licenza}.\n"
            f"Fonte: https://huggingface.co/{nome} (revisione {rev}, {origine}).\n"
            "Modifiche per TERS Industry: pesi convertiti in float16, vocabolario in JSON.\n"
        )

    righe = []
    for file in ["config.json", "model.safetensors", "vocab.ters-industry.json", "ATTRIBUZIONE.txt"]:
        righe.append(f"{sha256(os.path.join(dest, file))}  {file}\n")
    with open(os.path.join(dest, "MANIFEST.sha256"), "w", encoding="utf-8") as f:
        f.writelines(righe)
    print(f"{coppia}: pronto ({nome} @ {rev[:10]}, licenza {licenza})")


def tensori_safetensors(percorso):
    """Nomi dei tensori, letti dall'intestazione (niente pickle)."""
    with open(percorso, "rb") as f:
        n = struct.unpack("<Q", f.read(8))[0]
        intestazione = json.loads(f.read(n))
    return {k for k in intestazione if k != "__metadata__"}


def modello_completo(cartella):
    manifesto = os.path.join(cartella, "MANIFEST.sha256")
    pesi = os.path.join(cartella, "model.safetensors")
    if not (os.path.isfile(manifesto) and os.path.isfile(pesi)):
        return False
    # Candle (Marian) legge solo model.shared.weight. Un modello già in cache
    # senza quel tensore va rifatto, altrimenti la CI resta rossa.
    return "model.shared.weight" in tensori_safetensors(pesi)


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(2)
    if sys.argv[1] == "--controlla":
        errori = []
        for coppia in sys.argv[2:] or COPPIE:
            if coppia not in MODELLI:
                sys.exit(f"coppia non prevista: {coppia}")
            try:
                controlla(coppia)
            except (Exception, SystemExit) as e:  # noqa: BLE001 - si elencano tutti
                print(f"{coppia}: ERRORE {MODELLI[coppia][0]}: {str(e)[:200]}")
                errori.append(coppia)
        if errori:
            sys.exit(f"coppie con errori: {' '.join(errori)}")
        return
    radice = sys.argv[1]
    coppie = sys.argv[2:] or COPPIE
    for coppia in coppie:
        if coppia not in MODELLI:
            sys.exit(f"coppia non prevista: {coppia}")
        dest = os.path.join(radice, coppia)
        if modello_completo(dest):
            print(f"{coppia}: già presente")
            continue
        if os.path.isdir(dest):
            print(f"{coppia}: incompleto, si rifà")
        prepara(coppia, radice)
    scrivi_pacchetto(radice)


def scrivi_pacchetto(radice):
    """Manifesto del pacchetto: impronta di ogni MANIFEST.sha256 di coppia."""
    righe = []
    if not os.path.isdir(radice):
        return
    for nome in sorted(os.listdir(radice)):
        man = os.path.join(radice, nome, "MANIFEST.sha256")
        if os.path.isfile(man):
            righe.append(f"{sha256(man)}  {nome}/MANIFEST.sha256\n")
    with open(os.path.join(radice, "PACCHETTO.sha256"), "w", encoding="utf-8") as f:
        f.writelines(righe)
    print(f"PACCHETTO.sha256: {len(righe)} modelli")


if __name__ == "__main__":
    main()
