#!/usr/bin/env python3
"""IRSS - prepara i modelli di traduzione OPUS-MT per il PC del tecnico.

Uso:
    pip install numpy sentencepiece safetensors huggingface_hub
    python prepara-modelli-traduzione.py CARTELLA [it-en en-it ...]

Per ogni coppia scarica Helsinki-NLP/opus-mt-<da>-<a> (revisione registrata),
usa SOLO pesi in formato safetensors (mai file pickle di PyTorch, che possono
eseguire codice), li salva in float16, il vocabolario in vocab.irss.json, la
configurazione ridotta, l'attribuzione e il manifesto SHA-256. IRSS rifiuta un
modello se un file non corrisponde al manifesto.

Serve solo a chi prepara i modelli (rete e Python); il PC del tecnico usa
soltanto i file prodotti, senza rete.
"""

import hashlib
import json
import os
import sys

COPPIE = ["it-en", "en-it", "it-de", "de-it", "it-fr", "fr-it", "it-es", "es-it"]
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


def prepara(coppia, radice):
    import numpy as np
    import sentencepiece as spm
    from huggingface_hub import HfApi, hf_hub_download
    from safetensors.numpy import load_file, save_file

    api = HfApi()
    nome = f"Helsinki-NLP/opus-mt-{coppia}"
    info = api.model_info(nome)
    rev, origine = revisione_safetensors(api, nome)
    licenza = getattr(info.card_data, "license", None) if info.card_data else None
    licenza = licenza or "CC-BY-4.0 (progetto OPUS-MT)"
    dest = os.path.join(radice, coppia)
    os.makedirs(dest, exist_ok=True)

    # Configurazione: solo i campi letti da IRSS, con i valori predefiniti.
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

    # Pesi in float16 (metà spazio); IRSS calcola in float32.
    originali = load_file(hf_hub_download(nome, "model.safetensors", revision=rev))
    pesi = {
        k: np.ascontiguousarray(v.astype(np.float16))
        for k, v in originali.items()
        if not k.endswith("embed_positions.weight") and k != "lm_head.weight"
    }
    save_file(pesi, os.path.join(dest, "model.safetensors"))

    # Vocabolario: pezzi SentencePiece della lingua di partenza + id comuni.
    sp = spm.SentencePieceProcessor(
        model_file=hf_hub_download(nome, "source.spm", revision=rev)
    )
    pezzi = [[sp.id_to_piece(i), sp.get_score(i)] for i in range(sp.get_piece_size())]
    with open(hf_hub_download(nome, "vocab.json", revision=rev), encoding="utf-8") as f:
        vocab = json.load(f)
    with open(os.path.join(dest, "vocab.irss.json"), "w", encoding="utf-8") as f:
        json.dump({"source": pezzi, "vocab": vocab}, f, ensure_ascii=False)

    with open(os.path.join(dest, "ATTRIBUZIONE.txt"), "w", encoding="utf-8") as f:
        f.write(
            f"Modello di traduzione {nome} (OPUS-MT, Helsinki-NLP, Università di Helsinki).\n"
            f"Autori: Jörg Tiedemann, Santhosh Thottingal e altri - progetto OPUS-MT.\n"
            f"Licenza: {licenza}.\n"
            f"Fonte: https://huggingface.co/{nome} (revisione {rev}, {origine}).\n"
            "Modifiche per IRSS: pesi convertiti in float16, vocabolario in JSON.\n"
        )

    righe = []
    for file in ["config.json", "model.safetensors", "vocab.irss.json", "ATTRIBUZIONE.txt"]:
        righe.append(f"{sha256(os.path.join(dest, file))}  {file}\n")
    with open(os.path.join(dest, "MANIFEST.sha256"), "w", encoding="utf-8") as f:
        f.writelines(righe)
    print(f"{coppia}: pronto ({nome} @ {rev[:10]}, licenza {licenza})")


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(2)
    radice = sys.argv[1]
    coppie = sys.argv[2:] or COPPIE
    for coppia in coppie:
        if coppia not in COPPIE:
            sys.exit(f"coppia non prevista: {coppia}")
        if os.path.exists(os.path.join(radice, coppia, "MANIFEST.sha256")):
            print(f"{coppia}: già presente")
            continue
        prepara(coppia, radice)


if __name__ == "__main__":
    main()
