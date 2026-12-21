# /// script
# requires-python = ">=3.12"
# dependencies = [
#   "numpy>=2.2", "scipy>=1.14", "soundfile>=0.12", "onnx>=1.18", "onnxruntime>=1.22",
#   "torch>=2.5", "wordfreq>=3.1",
# ]
# ///
"""Treino local e offline do modelo da palavra "Orion" para o frontend do oww-rs 0.3.3 (F15.06).

Uso: uv run scripts/treinar_orion_wake.py sintetizar PASTA
     uv run scripts/treinar_orion_wake.py montar PASTA
     uv run scripts/treinar_orion_wake.py treinar PASTA BUNDLE
     uv run scripts/treinar_orion_wake.py avaliar CORPUS_REAL.json BUNDLE

sintetizar: falas offline com espeak-ng, MBROLA, flite e pico (nada sai do computador). Vozes de
            validação e de teste nunca entram no treino. No Ubuntu: espeak-ng mbrola mbrola-br1
            mbrola-br2 mbrola-br3 mbrola-br4 mbrola-pt1 mbrola-es1 mbrola-es2 mbrola-es3 mbrola-es4
            mbrola-it3 mbrola-it4 mbrola-fr1 mbrola-fr4 mbrola-de4 mbrola-de5 mbrola-us1 mbrola-us2
            mbrola-us3 mbrola-en1 flite libttspico-utils.
montar:     ruído (branco, rosa, marrom, rede elétrica, ventilador, música, teclado, várias vozes),
            eco, filtros e nível; calcula os recursos com o mesmo frontend do oww-rs.
treinar:    MLP 1536 -> 256 -> 128 -> 1. Um modelo só com as vozes de treino escolhe o limiar na
            validação e é medido no teste, com a regra de disparo do oww-rs; o modelo publicado
            repete o treino com todas as vozes. O bundle sai "candidate": só áudio real promove a
            "validated".
avaliar:    corpus real (WAV PCM16 mono 16 kHz descrito num corpus.json, como antes); promove a
            "validated" só com recall >=95%, <=0,5 falso/h, >=50 positivos e >=1 h negativo.

No dia a dia, a homologação com áudio real é `orion wake-homologar` no Windows: mede a cascata inteira
(acústico + Silero + Whisper) no microfone do usuário, sem gravar nada.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import sys
import tarfile
import urllib.request
import wave
from pathlib import Path

FRONTEND_SHA = "d2a492188104214331630dee9125e20b13b7d54cc375f28e01163d1490884ac7"
FRONTEND_FILES = {
    "melspectrogram.onnx": "ba2b0e0f8b7b875369a2c89cb13360ff53bac436f2895cced9f479fa65eb176f",
    "embedding_model.onnx": "70d164290c1d095d1d4ee149bc5e00543250a7316b59f31d056cff7bd3075c1f",
}
RATE = 16000
SEED = 0
# Orçamento de falsos alarmes do modelo acústico sozinho, medido nas vozes sintéticas de validação
# (fala contínua o tempo todo, bem mais densa que uma sala de verdade). A meta da F15.06 (<= 0,5/h)
# vale para a cascata inteira: cada disparo acústico ainda passa pelo Silero e pelo Whisper, e a
# homologação no microfone mede o conjunto. Aqui o acerto vem primeiro: o que o acústico perde, a
# cascata não recupera; o que ele deixa passar, o Whisper ainda barra.
ACOUSTIC_FA_BUDGET = 25.0
THRESHOLDS = [0.3, 0.4, 0.5, 0.6, 0.7, 0.75, 0.8, 0.85, 0.9, 0.93, 0.95]

sys.path.insert(0, str(Path(__file__).parent))


def frontend_dir(base: Path) -> Path:
    """Baixa (uma vez) e confere o frontend embutido no crate oww-rs 0.3.3."""
    directory = base / "frontend"
    directory.mkdir(parents=True, exist_ok=True)
    names = list(FRONTEND_FILES)
    if not all(
        (directory / n).is_file()
        and hashlib.sha256((directory / n).read_bytes()).hexdigest() == FRONTEND_FILES[n]
        for n in names
    ):
        # URL fixa; valida o pacote inteiro antes de ler só os dois membros esperados.
        with urllib.request.urlopen(
            "https://crates.io/api/v1/crates/oww-rs/0.3.3/download", timeout=60
        ) as response:
            data = response.read(50 * 1024 * 1024)
        if hashlib.sha256(data).hexdigest() != FRONTEND_SHA:
            raise ValueError("SHA-256 do frontend openWakeWord não confere")
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            for name in names:
                member = archive.extractfile(f"oww-rs-0.3.3/models/{name}")
                if member is None:
                    raise ValueError("Frontend incompleto")
                content = member.read()
                if hashlib.sha256(content).hexdigest() != FRONTEND_FILES[name]:
                    raise ValueError("Hash do arquivo de frontend não confere")
                (directory / name).write_bytes(content)
    os.environ["ORION_WAKE_FRONTEND"] = str(directory)
    return directory


def synthesize(base: Path):
    os.environ["ORION_WAKE_RAW"] = str(base / "falas")
    (base / "falas").mkdir(parents=True, exist_ok=True)
    from orion_wake import sintese

    print("falas base:", sintese.run(extra=False))
    print("frases extras:", sintese.run(extra=True))


def assemble(base: Path):
    frontend_dir(base)
    os.environ["ORION_WAKE_RAW"] = str(base / "falas")
    from orion_wake import montagem

    out = base / "recursos"
    out.mkdir(parents=True, exist_ok=True)
    montagem.build("validation", 2, 1, out / "val")
    montagem.build_streams("validation", 1, out / "val_stream")
    montagem.build("test", 2, 1, out / "test")
    montagem.build_streams("test", 1, out / "test_stream")
    montagem.build("train", 4, 2, out / "train")


def train(base: Path, bundle: Path):
    import numpy as np
    import onnxruntime as ort
    import torch

    from orion_wake import treino

    data = base / "recursos"
    # 1) Modelo de medida: treina só com as vozes de treino, escolhe o limiar na validação e mede no teste.
    held = treino.train(data, ["train"], seed=SEED)
    val = treino.evaluate(held, treino.Data(data, "val"), treino.Data(data, "val_stream"), THRESHOLDS)
    chosen = treino.choose_threshold(val, ACOUSTIC_FA_BUDGET)
    test = treino.evaluate(held, treino.Data(data, "test"), treino.Data(data, "test_stream"), [chosen["thr"]])[0]
    # 2) Modelo publicado: mesmas escolhas, treinado com todas as vozes (mais gente, inclusive as duas
    #    vozes MBROLA brasileiras que a medida deixou de fora). As métricas do relatório são as do passo 1.
    net = treino.train(data, ["train", "val", "test", "val_stream", "test_stream"], seed=SEED)
    bundle.mkdir(parents=True, exist_ok=True)
    treino.export(net, bundle / "orion.onnx")
    # O ONNX exportado tem de dar as mesmas notas que a rede treinada.
    x = treino.Data(data, "val").windows(np.arange(64))
    with torch.no_grad():
        reference = torch.sigmoid(net(x)).numpy()
    session = ort.InferenceSession(str(bundle / "orion.onnx"), providers=["CPUExecutionProvider"])
    exported = np.array([session.run(None, {"input": w.reshape(1, 16, 96).numpy()})[0].item() for w in x])
    if np.abs(exported - reference).max() > 1e-4:
        raise ValueError("ONNX exportado diverge da rede treinada")
    model = (bundle / "orion.onnx").read_bytes()
    meta = [
        json.loads(line)
        for name in ("manifest.jsonl", "manifest_extra.jsonl")
        for line in (base / "falas" / name).open(encoding="utf-8")
    ]
    voices = {s: sorted({m["speaker"] for m in meta if m["split"] == s}) for s in ("train", "validation", "test")}

    def positives(name):
        return sum(m["kind"] == "pos" for m in json.loads((data / f"{name}.meta.json").read_text()))

    def report(r, name, split):
        return {
            "recall": r["recall"],
            "false_alarms_per_hour": r["fa_h"],
            "false_alarms": r["fa"],
            "negative_hours": r["hours"],
            "positive_clips": positives(name),
            "voices": len(voices[split]),
        }

    manifest = {
        "keyword": "Orion",
        "status": "candidate",
        "sha256": hashlib.sha256(model).hexdigest(),
        "bytes": len(model),
        "threshold": chosen["thr"],
        "input_shape": [1, 16, 96],
        "metrics": None,
        "synthetic_report": {
            "real_audio": False,
            "pipeline": "acustico",
            "acoustic_fa_budget_per_hour": ACOUSTIC_FA_BUDGET,
            "measured_with": "modelo treinado só com as vozes de treino; o publicado usa também as de validação e teste",
            "detection_rule": "oww-rs 0.3.3: nota < 0,1 com >= 4 das 12 últimas acima do limiar, 2 s entre disparos",
            "validation": report(chosen, "val", "validation"),
            "test": report(test, "test", "test"),
            "test_voices": voices["test"],
        },
        "training_speakers": sorted(set(voices["train"]) | set(voices["validation"]) | set(voices["test"])),
        "synthetic_training": True,
        "seed": SEED,
    }
    (bundle / "orion.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps({"validacao": val, "escolhido": chosen, "teste": test}, indent=2))
    print("Candidato criado. Homologue no microfone: orion wake-homologar.")


# ---- Avaliação com áudio real gravado (corpus.json, como antes) -----------------------------------


def read_corpus(path: Path) -> dict:
    """REGRAS.md: conteúdo externo é dado; corpus só descreve arquivos de áudio."""
    corpus = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(corpus.get("synthetic"), bool) or not corpus.get("clips"):
        raise ValueError("Corpus exige synthetic e clips não vazios")
    speakers: dict[str, str] = {}
    for clip in corpus["clips"]:
        split = clip["split"]
        if split not in {"train", "validation", "test"}:
            raise ValueError("Split inválido")
        speaker = clip["speaker"]
        if speaker in speakers and speakers[speaker] != split:
            raise ValueError("Um locutor/grupo não pode aparecer em splits diferentes")
        speakers[speaker] = split
        if not isinstance(clip["positive"], bool):
            raise ValueError("Rótulo positive precisa ser booleano")
        resolved = (path.parent / clip["path"]).resolve()
        if not resolved.is_relative_to(path.parent.resolve()):
            raise ValueError("Áudio precisa ficar dentro da pasta do corpus")
        clip["file"] = resolved
        if "sha256" in clip:
            with resolved.open("rb") as audio:
                if hashlib.file_digest(audio, "sha256").hexdigest() != clip["sha256"]:
                    raise ValueError("Hash do áudio do corpus não confere")
    return corpus


def publishable(metrics: dict) -> bool:
    """Um candidato sintético nunca é promovido silenciosamente a modelo final."""
    return (
        metrics["real_audio"] is True
        and metrics["positive_clips"] >= 50
        and metrics["negative_seconds"] >= 3600
        and 0.95 <= metrics["recall"] <= 1
        and 0 <= metrics["false_alarms_per_hour"] <= 0.5
    )


def read_audio(path: Path):
    import numpy as np

    with wave.open(str(path), "rb") as audio:
        if (audio.getframerate(), audio.getnchannels(), audio.getsampwidth()) != (RATE, 1, 2):
            raise ValueError(f"WAV precisa ser PCM16 mono 16 kHz: {path}")
        return np.frombuffer(audio.readframes(audio.getnframes()), dtype="<i2").astype(np.float32) / 32768


def evaluate_real(corpus_path: Path, bundle: Path):
    import onnxruntime as ort

    corpus = read_corpus(corpus_path)
    manifest_path = bundle / "orion.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if hashlib.sha256((bundle / "orion.onnx").read_bytes()).hexdigest() != manifest["sha256"]:
        raise ValueError("Hash do modelo não confere")
    frontend_dir(bundle.parent)
    from orion_wake import frontend, treino

    session = ort.InferenceSession(str(bundle / "orion.onnx"), providers=["CPUExecutionProvider"])
    positives = hits = false_alarms = 0
    negative_seconds = 0.0
    training = set(manifest["training_speakers"])
    for clip in corpus["clips"]:
        if clip["split"] != "test":
            continue
        if clip["speaker"] in training:
            raise ValueError("Avaliação contaminada por locutor usado no treino")
        audio = read_audio(clip["file"])
        windows = frontend.windows(frontend.embeddings(audio))
        probs = [session.run(None, {"input": w[None]})[0].item() for w in windows]
        detections = treino._detect(probs, manifest["threshold"], -10.0)
        if clip["positive"]:
            positives += 1
            hits += int(len(detections) > 0)
        else:
            false_alarms += len(detections)
            negative_seconds += len(audio) / RATE
    if not positives or not negative_seconds:
        raise ValueError("Teste exige positivos e áudio negativo")
    metrics = {
        "recall": hits / positives,
        "false_alarms_per_hour": false_alarms * 3600 / negative_seconds,
        "positive_clips": positives,
        "negative_seconds": negative_seconds,
        "real_audio": not corpus["synthetic"],
    }
    manifest["metrics"] = metrics
    manifest["status"] = "validated" if publishable(metrics) else "candidate"
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps({"status": manifest["status"], **metrics}, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for command in ["sintetizar", "montar"]:
        commands.add_parser(command).add_argument("directory", type=Path)
    sub = commands.add_parser("treinar")
    sub.add_argument("directory", type=Path)
    sub.add_argument("bundle", type=Path)
    sub = commands.add_parser("avaliar")
    sub.add_argument("corpus", type=Path)
    sub.add_argument("bundle", type=Path)
    args = parser.parse_args()
    if args.command == "sintetizar":
        synthesize(args.directory.resolve())
    elif args.command == "montar":
        assemble(args.directory.resolve())
    elif args.command == "treinar":
        train(args.directory.resolve(), args.bundle.resolve())
    else:
        evaluate_real(args.corpus, args.bundle)


if __name__ == "__main__":
    main()
