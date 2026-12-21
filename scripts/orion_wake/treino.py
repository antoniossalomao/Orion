"""Treina o classificador Orion (MLP sobre a janela 16x96 do oww-rs) e exporta um ONNX simples para o tract.

O rótulo positivo é um pulso curto logo depois do fim da palavra (0 a 0,48 s): o oww-rs só dispara
quando a nota cai abaixo de 0,1 com pelo menos 4 das 12 últimas acima do limiar, então o modelo
precisa subir no fim do "Orion" e descer logo depois.
"""
import json, time
from collections import deque
from pathlib import Path
import numpy as np, torch, torch.nn as nn

torch.set_num_threads(4)

class Data:
    def __init__(self, D, names):
        names = [names] if isinstance(names, str) else names
        E, Y, off, self.meta = [], [], [0], []
        for name in names:
            d = np.load(D / f"{name}.npz")
            E.append(d["E"]); Y.append(d["Y"] if "Y" in d else np.zeros(len(d["E"]), np.int8))
            off += list(d["off"][1:] + off[-1])
            self.meta += json.loads((D / f"{name}.meta.json").read_text())
        self.E, self.Y, self.off = np.concatenate(E), np.concatenate(Y), np.asarray(off, np.int64)
        n = len(self.off) - 1
        clip = np.repeat(np.arange(n), np.diff(self.off))
        self.pad_index = np.arange(len(self.E)) + 15 * (clip + 1)
        P = np.zeros((len(self.E) + 15 * n, 96), np.float16)
        P[self.pad_index] = self.E
        self.P = torch.from_numpy(P)
        self.rel = torch.arange(-15, 1)
    def windows(self, idx):
        p = torch.from_numpy(self.pad_index[idx])
        return self.P[p[:, None] + self.rel].float().reshape(len(idx), -1)
    def clip_windows(self, k):
        return self.windows(np.arange(self.off[k], self.off[k + 1]))

class Net(nn.Module):
    def __init__(self, mean, scale, h1=256, h2=128):
        super().__init__()
        self.register_buffer("mean", torch.tensor(mean)); self.register_buffer("scale", torch.tensor(scale))
        self.f = nn.Sequential(nn.Linear(1536, h1), nn.ReLU(), nn.Dropout(0.25), nn.Linear(h1, h2), nn.ReLU(), nn.Dropout(0.25), nn.Linear(h2, 1))
    def forward(self, x):
        return self.f((x - self.mean) / self.scale).squeeze(-1)

def _detect(probs, thr, last):
    """Regra do oww-rs 0.3.3 (`OwwModel::detect`), com o relógio em tempo de áudio."""
    hist = deque(maxlen=12); hits = []
    for i, p in enumerate(probs):
        hist.append(p); t = (i + 1) * 0.08
        if p < 0.1 and sum(v > thr for v in hist) > 3 and t - last > 2.0:
            hits.append(t); last = t
    return hits

@torch.no_grad()
def scores(net, data, k):
    net.eval(); return torch.sigmoid(net(data.clip_windows(k))).numpy()

@torch.no_grad()
def evaluate(net, val, stream, thrs):
    net.eval()
    pos = [k for k, m in enumerate(val.meta) if m["kind"] == "pos"]
    P = [(scores(net, val, k), val.meta[k]["word_end"]) for k in pos]
    S = [torch.sigmoid(net(stream.clip_windows(k))).numpy() for k in range(len(stream.off) - 1)]
    hours = sum(m["seconds"] for m in stream.meta) / 3600
    negclips = [k for k, m in enumerate(val.meta) if m["kind"].startswith(("neg", "noise"))]
    out = []
    for t in thrs:
        hit = sum(any(we <= h <= we + 1.6 for h in _detect(p, t, -10)) for p, we in P)
        fa = sum(len(_detect(s, t, -10)) for s in S)
        fa_clips = sum(len(_detect(scores(net, val, k), t, -10)) > 0 for k in negclips[:3000])
        out.append(dict(thr=t, recall=hit / len(P), fa_h=fa / hours, fa=fa, hours=hours, neg_clips_fired=fa_clips))
    return out

def train(D, names=("train",), epochs=10, h1=256, h2=128, neg_w=1.0, seed=0, log=print):
    torch.manual_seed(seed); np.random.seed(seed)
    tr = Data(D, list(names))
    lab = tr.Y
    pos = np.flatnonzero(lab == 1); neg = np.flatnonzero(lab == 0)
    log(f"quadros de treino {len(lab)}: {len(pos)} positivos, {len(neg)} negativos")
    samp = tr.windows(np.random.choice(len(lab), min(len(lab), 60000), replace=False))
    mean = samp.mean(0).numpy(); scale = np.maximum(samp.std(0).numpy(), 0.01)
    net = Net(mean, scale, h1, h2)
    opt = torch.optim.AdamW(net.parameters(), lr=1e-3, weight_decay=1e-4)
    bs = 1024; steps = max(100, epochs * len(pos) * 4 // bs)
    sched = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=2e-3, total_steps=steps)
    hard = np.zeros(0, np.int64)
    t0 = time.time()
    for step in range(steps):
        net.train()
        npos = bs // 4
        bi = [np.random.choice(pos, npos)]
        if len(hard) and step > steps // 3:
            bi += [np.random.choice(hard, bs // 4), np.random.choice(neg, bs - npos - bs // 4)]
        else:
            bi += [np.random.choice(neg, bs - npos)]
        idx = np.concatenate(bi)
        x = tr.windows(idx); y = torch.from_numpy((lab[idx] == 1).astype(np.float32))
        w = torch.where(y > 0, torch.tensor(1.0), torch.tensor(neg_w))
        loss = (nn.functional.binary_cross_entropy_with_logits(net(x), y, reduction="none") * w).mean()
        opt.zero_grad(); loss.backward(); opt.step(); sched.step()
        if step % 1000 == 0:
            log(f"passo {step}/{steps} perda {loss.item():.4f} {time.time()-t0:.0f}s")
        if step == steps // 3:
            # negativos difíceis: os quadros negativos com nota mais alta entram em todo lote daqui em diante
            with torch.no_grad():
                net.eval(); sc = []
                sub = np.random.choice(neg, min(len(neg), 600000), replace=False)
                for b in range(0, len(sub), 8192):
                    sc.append(torch.sigmoid(net(tr.windows(sub[b:b + 8192]))).numpy())
                sc = np.concatenate(sc); hard = sub[sc > 0.2]
                log(f"negativos difíceis: {len(hard)}")
    net.eval()
    return net

def choose_threshold(res, max_fa_h):
    """Maior acerto com falso/h dentro do orçamento; sem nenhum dentro, o de menos falsos."""
    ok = [r for r in res if r["fa_h"] <= max_fa_h]
    return max(ok, key=lambda r: (r["recall"], -r["thr"])) if ok else min(res, key=lambda r: (r["fa_h"], -r["recall"]))

def export(net, path):
    import onnx
    from onnx import TensorProto, helper, numpy_helper
    net.eval(); sd = {k: v.detach().numpy().astype(np.float32) for k, v in net.state_dict().items()}
    lin = [m for m in net.f if isinstance(m, nn.Linear)]
    consts = {"shape": np.array([1, 1536], np.int64), "mean": sd["mean"], "scale": sd["scale"]}
    nodes = [helper.make_node("Reshape", ["input", "shape"], ["flat"]), helper.make_node("Sub", ["flat", "mean"], ["c"]),
             helper.make_node("Div", ["c", "scale"], ["h0"])]
    for i, l in enumerate(lin):
        consts[f"w{i}"] = l.weight.detach().numpy().T.astype(np.float32).copy(); consts[f"b{i}"] = l.bias.detach().numpy().astype(np.float32)
        nodes += [helper.make_node("MatMul", [f"h{i}", f"w{i}"], [f"m{i}"]), helper.make_node("Add", [f"m{i}", f"b{i}"], [f"a{i}"])]
        if i < len(lin) - 1:
            nodes.append(helper.make_node("Relu", [f"a{i}"], [f"h{i+1}"]))
    nodes.append(helper.make_node("Sigmoid", [f"a{len(lin)-1}"], ["probability"]))
    g = helper.make_graph(nodes, "Orion", [helper.make_tensor_value_info("input", TensorProto.FLOAT, [1, 16, 96])],
                          [helper.make_tensor_value_info("probability", TensorProto.FLOAT, [1, 1])],
                          [numpy_helper.from_array(v, k) for k, v in consts.items()])
    m = helper.make_model(g, opset_imports=[helper.make_opsetid("", 13)], ir_version=8)
    onnx.checker.check_model(m); onnx.save(m, path)

