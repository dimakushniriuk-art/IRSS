#!/usr/bin/env python3
"""IRSS - prepara i modelli di traduzione OPUS-MT per il PC del tecnico.

Uso:
    pip install torch transformers sentencepiece safetensors huggingface_hub
    python prepara-modelli-traduzione.py CARTELLA [it-en en-it ...]

Per ogni coppia scarica Helsinki-NLP/opus-mt-<da>-<a> (revisione registrata),
salva i pesi in float16 (safetensors), il vocabolario in vocab.irss.json, la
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


def prepara(coppia, radice):
    import sentencepiece as spm
    import torch
    from huggingface_hub import hf_hub_download, model_info
    from safetensors.torch import save_file
    from transformers import MarianMTModel

    nome = f"Helsinki-NLP/opus-mt-{coppia}"
    info = model_info(nome)
    rev = info.sha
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
    modello = MarianMTModel.from_pretrained(nome, revision=rev)
    pesi = {
        k: v.detach().to(torch.float16).contiguous().clone()
        for k, v in modello.state_dict().items()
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
            f"Fonte: https://huggingface.co/{nome} (revisione {rev}).\n"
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
