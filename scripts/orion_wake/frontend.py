"""Frontend openWakeWord idêntico ao do oww-rs 0.3.3, em lote (mesmos números do modo streaming).

O mel do oww normaliza o piso em dB por bloco (480 de sobra + 1280 novas); em lote o modelo usaria o
máximo do lote inteiro, então cada bloco vai numa chamada. O buffer de mel e o de embeddings começam
com zeros, como no oww-rs.
"""
import os
import numpy as np, onnxruntime as ort
from collections import deque
HOP = 1280
_s = {}
FRONTEND_DIR = None

def sessions(d=None, threads=1):
    d = d or FRONTEND_DIR or os.environ["ORION_WAKE_FRONTEND"]
    if "mel" not in _s:
        o = ort.SessionOptions(); o.intra_op_num_threads = threads
        _s["mel"] = ort.InferenceSession(f"{d}/melspectrogram.onnx", o, providers=["CPUExecutionProvider"])
        _s["emb"] = ort.InferenceSession(f"{d}/embedding_model.onnx", o, providers=["CPUExecutionProvider"])
    return _s["mel"], _s["emb"]

def embeddings(audio):
    """audio float32 [-1,1] 16 kHz -> (n_chunks, 96) embeddings, um por bloco de 80 ms.
    O mel do oww normaliza por bloco (lookback 480 + 1280), então cada bloco vai separado, em lote."""
    mel, emb = sessions()
    n = (len(audio) + HOP - 1) // HOP
    x = np.zeros(480 + n * HOP, np.float32); x[480:480 + len(audio)] = audio
    blocks = np.lib.stride_tricks.sliding_window_view(x, 1760)[::HOP][:n]
    # Um bloco por chamada: em lote, o modelo de mel limita o piso em dB pelo máximo do lote inteiro.
    name = mel.get_inputs()[0].name
    m = np.concatenate([mel.run(None, {name: blocks[i:i + 1]})[0].reshape(8, 32) for i in range(n)]) / 10 + 2
    m = np.concatenate([np.zeros((80, 32), np.float32), m])
    idx = 80 + 8 * (np.arange(n) + 1)
    wins = np.stack([m[e - 76:e] for e in idx])[..., None]
    out = []
    for b in range(0, n, 1024):
        out.append(emb.run(None, {emb.get_inputs()[0].name: wins[b:b + 1024]})[0].reshape(-1, 96))
    return np.concatenate(out) if out else np.zeros((0, 96), np.float32)

def windows(e):
    """(n,96) -> (n,16,96) com zeros iniciais como o buffer do oww-rs."""
    p = np.concatenate([np.zeros((15, 96), np.float32), e])
    return np.lib.stride_tricks.sliding_window_view(p, (16, 96))[:, 0]

def streaming(audio):
    mel, emb = sessions()
    lookback = np.zeros(480, np.float32)
    mels = deque([np.zeros((8, 32), np.float32) for _ in range(10)], maxlen=10)
    vec = deque([np.zeros(96, np.float32) for _ in range(16)], maxlen=16)
    out = []
    for off in range(0, len(audio), HOP):
        c = np.zeros(HOP, np.float32); part = audio[off:off + HOP]; c[:len(part)] = part
        d = np.concatenate([lookback, c])[None, :]; lookback = c[-480:]
        r = mel.run(None, {mel.get_inputs()[0].name: d})[0].reshape(8, 32)
        mels.append(r / 10 + 2)
        dd = np.concatenate(mels)[4:].reshape(1, 76, 32, 1)
        vec.append(emb.run(None, {emb.get_inputs()[0].name: dd})[0].reshape(96))
        out.append(np.stack(vec).copy())
    return np.stack(out)

def detect(probs, threshold, rate_hop=0.08):
    """Regra do oww-rs: dispara quando p<0,1, >=4 das 12 últimas > limiar, 2 s depois da anterior.
    O relógio começa no início (Instant::now na criação), então nada dispara nos primeiros 2 s."""
    hist = deque(maxlen=12); last = 0.0; hits = []
    for i, p in enumerate(probs):
        hist.append(p); t = (i + 1) * rate_hop
        above = [v for v in hist if v > threshold]
        if p < 0.1 and len(above) > 3 and t - last > 2.0:
            hits.append(t); last = t
    return hits
