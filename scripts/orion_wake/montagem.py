"""Monta clipes aumentados (ruído, eco, filtros, nível) e calcula os embeddings do frontend oww-rs."""
import json, os, random, sys
from multiprocessing import Pool
from pathlib import Path
import numpy as np, soundfile as sf
from scipy.signal import butter, sosfilt, fftconvolve, resample_poly
from . import frontend as feats

RAW = Path(os.environ.get("ORION_WAKE_RAW", "corpus"))
SR = 16000
# Pulso positivo depois do fim da palavra: 8 quadros de 80 ms. O oww-rs pede >= 4 das 12 últimas
# acima do limiar e a nota caindo abaixo de 0,1 logo depois.
PULSE = 0.64
CLIPS = {}

def load_manifest():
    out = {}
    for name in ["manifest.jsonl", "manifest_extra.jsonl"]:
        p = RAW / name
        if p.exists():
            for l in p.open(encoding="utf-8"):
                j = json.loads(l); out[j["path"]] = j
    return list(out.values())

def audio(path):
    a = CLIPS.get(path)
    if a is None:
        a, _ = sf.read(RAW / path, dtype="float32")
        if len(CLIPS) < 4000:
            CLIPS[path] = a
    return a

def rms(x):
    return float(np.sqrt(np.mean(x.astype(np.float64) ** 2) + 1e-12))

def colored(n, rng, beta):
    f = np.fft.rfftfreq(n, 1 / SR); f[0] = f[1]
    spec = (rng.standard_normal(len(f)) + 1j * rng.standard_normal(len(f))) / f ** (beta / 2)
    x = np.fft.irfft(spec, n).astype(np.float32)
    return x / (rms(x) + 1e-9)

def noise(n, rng, kind, pool):
    t = np.arange(n) / SR
    if kind == "white":
        x = rng.standard_normal(n).astype(np.float32)
    elif kind == "pink":
        x = colored(n, rng, 1.0)
    elif kind == "brown":
        x = colored(n, rng, 2.0)
    elif kind == "hum":
        f0 = rng.choice([50.0, 60.0])
        x = sum(rng.uniform(0.2, 1) / k * np.sin(2 * np.pi * f0 * k * t + rng.uniform(0, 6.3)) for k in range(1, 8)).astype(np.float32)
        x += 0.05 * rng.standard_normal(n).astype(np.float32)
    elif kind == "fan":
        x = colored(n, rng, 1.5) * (1 + 0.3 * np.sin(2 * np.pi * rng.uniform(0.2, 3) * t)).astype(np.float32)
        x = sosfilt(butter(4, rng.uniform(400, 2500), "low", fs=SR, output="sos"), x).astype(np.float32)
    elif kind == "music":
        x = np.zeros(n, np.float32); pos = 0
        while pos < n:
            d = int(SR * rng.uniform(0.15, 0.8)); seg = np.arange(min(d, n - pos)) / SR
            root = 110 * 2 ** (rng.integers(0, 24) / 12)
            chord = sum(np.sin(2 * np.pi * root * r * h * seg) / h for r in rng.choice([[1, 1.26, 1.5], [1, 1.19, 1.5], [1, 1.5, 2]]) for h in (1, 2, 3))
            env = np.exp(-seg * rng.uniform(1, 6))
            x[pos:pos + len(seg)] += (chord * env).astype(np.float32)
            if rng.random() < 0.5:
                k = min(int(0.05 * SR), len(seg)); x[pos:pos + k] += rng.standard_normal(k).astype(np.float32) * np.exp(-np.arange(k) / 200) * 2
            pos += len(seg)
    elif kind == "keys":
        x = 0.02 * rng.standard_normal(n).astype(np.float32)
        for c in rng.integers(0, n, int(n / SR * rng.uniform(2, 8))):
            k = min(400, n - c); x[c:c + k] += rng.standard_normal(k).astype(np.float32) * np.exp(-np.arange(k) / 60)
    elif kind == "babble":
        x = np.zeros(n, np.float32)
        for _ in range(int(rng.integers(3, 7))):
            a = audio(pool[int(rng.integers(len(pool)))]["path"]); a = np.tile(a, n // len(a) + 1)
            o = int(rng.integers(0, len(a) - n + 1)); x += a[o:o + n] / (rms(a) + 1e-9)
    else:
        x = rng.standard_normal(n).astype(np.float32) * 0.01
    return (x / (rms(x) + 1e-9)).astype(np.float32)

NOISES = ["white", "pink", "brown", "hum", "fan", "music", "keys", "babble", "babble", "pink", "quiet"]

def reverb(x, rng):
    rt = rng.uniform(0.15, 0.9); L = int(rt * SR)
    t = np.arange(L) / SR
    h = rng.standard_normal(L) * np.exp(-6.9 * t / rt)
    h[0] = rng.uniform(1.5, 6) * np.abs(h).max()
    h = h / np.sqrt(np.sum(h ** 2))
    return fftconvolve(x, h)[: len(x) + L // 2].astype(np.float32)

def colorize(x, rng):
    if rng.random() < 0.5:
        x = sosfilt(butter(2, rng.uniform(60, 350), "high", fs=SR, output="sos"), x)
    if rng.random() < 0.4:
        x = sosfilt(butter(4, rng.uniform(3000, 7500), "low", fs=SR, output="sos"), x)
    return np.asarray(x, np.float32)

def warp(x, rng):
    """Muda tom, formantes e duração juntos (como trato vocal maior ou menor)."""
    f = rng.uniform(0.85, 1.18)
    return resample_poly(x, int(round(f * 100)), 100).astype(np.float32)

def finish(speech, rng, pool, snr_lo=0, snr_hi=32):
    """Fala + eco + ruído de fundo, num nível aleatório."""
    if rng.random() < 0.55:
        speech = reverb(speech, rng)
    speech = colorize(speech, rng)
    target = 10 ** (rng.uniform(-42, -12) / 20)
    speech = speech * (target / (rms(speech[np.abs(speech) > 0.02 * np.abs(speech).max()]) + 1e-9))
    kind = NOISES[int(rng.integers(len(NOISES)))]
    nz = noise(len(speech), rng, kind, pool)
    snr = rng.uniform(snr_lo, snr_hi) if kind != "quiet" else 60
    mix = speech + nz * target / 10 ** (snr / 20)
    floor = 10 ** (rng.uniform(-75, -55) / 20)
    mix += rng.standard_normal(len(mix)).astype(np.float32) * floor
    peak = np.abs(mix).max()
    if peak > 0.99:
        mix *= 0.99 / peak
    return mix.astype(np.float32)

def silence(sec, rng):
    return np.zeros(int(sec * SR), np.float32)

def word_bounds(a):
    e = np.abs(a); thr = 0.08 * e.max()
    act = np.flatnonzero(e > thr)
    return act[0], act[-1]

def make_positive(task):
    split, path, seed, pools = task
    rng = np.random.default_rng(seed)
    word = audio(path)
    if rng.random() < 0.5:
        word = warp(word, rng)
    s0, s1 = word_bounds(word)
    parts = [silence(rng.uniform(0.3, 1.4), rng)]
    if rng.random() < 0.3 and pools["prefix"]:
        parts += [audio(pools["prefix"][int(rng.integers(len(pools["prefix"])))]), silence(rng.uniform(0.03, 0.3), rng)]
    start = sum(len(p) for p in parts)
    parts.append(word)
    parts.append(silence(rng.uniform(0.05, 0.6), rng))
    if rng.random() < 0.45 and pools["cmd"]:
        parts.append(audio(pools["cmd"][int(rng.integers(len(pools["cmd"])))]))
    parts.append(silence(rng.uniform(1.4, 2.0), rng))
    x = np.concatenate(parts)
    x = finish(x, rng, pools["babble"], 3, 32)
    ws, we = (start + s0) / SR, (start + s1) / SR
    e = feats.embeddings(x).astype(np.float16)
    t = (np.arange(len(e)) + 1) * 0.08
    y = np.zeros(len(e), np.int8)
    y[(t >= we) & (t <= we + PULSE)] = 1
    y[((t > we - 0.24) & (t < we)) | ((t > we + PULSE) & (t < we + PULSE + 0.32))] = -1
    return e, y, dict(kind="pos", word_start=ws, word_end=we, path=path)

def make_negative(task):
    split, paths, seed, pools, truncate = task
    rng = np.random.default_rng(seed)
    parts = [silence(rng.uniform(0.2, 1.0), rng)]
    for p in paths:
        a = audio(p)
        if truncate:
            s0, s1 = word_bounds(a); cut = int(s0 + (s1 - s0) * rng.uniform(0.35, 0.7)); a = a[:cut]
        parts += [a, silence(rng.uniform(0.1, 1.2), rng)]
    x = np.concatenate(parts)
    x = finish(x, rng, pools["babble"], 0, 32)
    e = feats.embeddings(x).astype(np.float16)
    return e, np.zeros(len(e), np.int8), dict(kind="neg_trunc" if truncate else "neg", paths=paths)

def make_noise(task):
    split, sec, seed, pools = task
    rng = np.random.default_rng(seed)
    n = int(sec * SR); kind = NOISES[int(rng.integers(len(NOISES)))]
    x = noise(n, rng, kind, pools["babble"]) * 10 ** (rng.uniform(-45, -15) / 20)
    e = feats.embeddings(x.astype(np.float32)).astype(np.float16)
    return e, np.zeros(len(e), np.int8), dict(kind="noise:" + kind)

def run(task):
    return task[0](task[1])

def build(split, n_aug_pos, n_aug_neg, out):
    man = [j for j in load_manifest() if j["split"] == split]
    by = lambda k: [j["path"] for j in man if j["kind"] == k]
    pools = {"prefix": by("prefix"), "cmd": by("cmd"), "babble": [j for j in man if j["kind"] == "sent"]}
    rng = random.Random({"train": 1, "validation": 2, "test": 3}[split] + 5)
    tasks = []
    seed = 1000 * {"train": 1, "validation": 2, "test": 3}[split]
    natural = {j["path"] for j in man if j["engine"] != "espeak" or j["voice"].startswith("mb-")}
    for p in by("pos"):
        # vozes de difones gravados valem 3x: são poucas e soam mais como gente
        for _ in range(n_aug_pos * (3 if p in natural else 1)):
            seed += 1; tasks.append((make_positive, (split, p, seed, pools)))
    short = by("conf") + by("cmd") + by("prefix")
    for _ in range(n_aug_neg):
        rng.shuffle(short)
        for i in range(0, len(short), 2):
            seed += 1; tasks.append((make_negative, (split, short[i:i + 2], seed, pools, False)))
    for p in by("pos"):
        seed += 1; tasks.append((make_negative, (split, [p], seed, pools, True)))
    sents = by("sent"); rng.shuffle(sents)
    for i in range(0, len(sents), 3):
        seed += 1; tasks.append((make_negative, (split, sents[i:i + 3], seed, pools, False)))
    for _ in range({"train": 600, "validation": 60, "test": 60}[split]):
        seed += 1; tasks.append((make_noise, (split, rng.uniform(5, 20), seed, pools)))
    print(split, len(tasks), "clipes", flush=True)
    E, Y, M, off = [], [], [], [0]
    with Pool(4) as pool:
        for i, (e, y, m) in enumerate(pool.imap(run, tasks, chunksize=8)):
            E.append(e); Y.append(y); M.append(m); off.append(off[-1] + len(e))
            if i % 2000 == 0:
                print(split, i, flush=True)
    np.savez(out, E=np.concatenate(E), Y=np.concatenate(Y), off=np.asarray(off, np.int64))
    Path(str(out) + ".meta.json").write_text(json.dumps(M))

def make_stream(task):
    """~10 min contínuos: frases, confusões e ruído, com condições trocando a cada 20-60 s."""
    split, paths, seed, pools = task
    rng = np.random.default_rng(seed)
    segs, cur, i = [], [], 0
    while i < len(paths):
        seg_len = rng.uniform(20, 60) * SR; parts = []; n = 0
        while n < seg_len and i < len(paths):
            if rng.random() < 0.08:
                g = silence(rng.uniform(2, 8), rng)
            else:
                g = audio(paths[i]); i += 1
                if rng.random() < 0.3:
                    g = warp(g, rng)
            parts += [g, silence(rng.uniform(0.15, 2.5), rng)]; n += len(g) + len(parts[-1])
        segs.append(finish(np.concatenate(parts), rng, pools["babble"], 0, 32)[: int(n)])
    x = np.concatenate(segs)
    e = feats.embeddings(x).astype(np.float16)
    return e, np.zeros(len(e), np.int8), dict(kind="stream", seconds=len(x) / SR)

def build_streams(split, reps, out):
    man = [j for j in load_manifest() if j["split"] == split]
    pools = {"babble": [j for j in man if j["kind"] == "sent"]}
    neg = [j["path"] for j in man if j["kind"] in ("sent", "conf", "cmd", "prefix")]
    rng = random.Random(77); tasks = []; seed = 9000
    for _ in range(reps):
        rng.shuffle(neg)
        for i in range(0, len(neg), 160):
            seed += 1; tasks.append((make_stream, (split, neg[i:i + 160], seed, pools)))
    print(split, "streams", len(tasks), flush=True)
    E, M, off = [], [], [0]
    with Pool(4) as pool:
        for e, y, m in pool.imap(run, tasks):
            E.append(e); M.append(m); off.append(off[-1] + len(e))
    np.savez(out, E=np.concatenate(E), off=np.asarray(off, np.int64))
    Path(str(out) + ".meta.json").write_text(json.dumps(M))
    print(split, "horas", sum(m["seconds"] for m in M) / 3600)

