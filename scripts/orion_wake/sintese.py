"""Falas cruas offline (espeak-ng, MBROLA, flite, pico): nada sai do computador.

Vozes separadas por conjunto: as de validação e de teste nunca aparecem no treino, para a medida
dizer como o modelo se sai com quem ele não ouviu.
"""
import hashlib, json, os, random, re, subprocess, sys, tempfile
from multiprocessing import Pool
from pathlib import Path
import numpy as np, soundfile as sf
from scipy.signal import resample_poly

OUT = Path(os.environ.get("ORION_WAKE_RAW", "corpus"))
random.seed(7)

ESPEAK = {
 "train": "m1 m2 m3 m4 m5 f1 f2 f3 f4 klatt klatt2 adam andrea andy annie antonio aunty belinda benjamin boris caleb david diogo ed edward gene grandma grandpa gustave henrique hugo iven john linda marcelo marco mario max michael mike miguel norbert pablo paul pedro quincy rob robert sandro shelby steph travis victor zac alex alicia denis jacky lee".split(),
 "validation": "m6 f5 klatt4 iven2 steph2 anika".split(),
 "test": "m7 m8 klatt3 klatt5 iven3 steph3 edward2 gene2 michel".split(),
}
MBROLA = {
 "train": [("mb-br1","pt"),("mb-br2","pt"),("mb-es1","es"),("mb-es2","es"),("mb-es3","es"),("mb-it3","it"),("mb-fr1","fr"),("mb-fr4","fr"),("mb-de4","de"),("mb-us1","en"),("mb-us2","en"),("mb-en1","en")],
 "validation": [("mb-pt1","pt"),("mb-es4","es"),("mb-de5","de")],
 "test": [("mb-br3","pt"),("mb-br4","pt"),("mb-us3","en"),("mb-it4","it")],
}
FLITE = {"train": ["kal16","awb"], "validation": ["rms"], "test": ["slt"]}
PICO = {"train": [("en-US","en"),("de-DE","de"),("fr-FR","fr")], "validation": [("it-IT","it")], "test": [("es-ES","es"),("en-GB","en")]}

POS = {"pt": ["Orion", "Órion", "Orion.", "Órion!", "Orion?", "Oríon"], "es": ["Orión", "Órion", "Orion"],
       "en": ["Orion", "Orion.", "Orion!"], "it": ["Orion", "Orion."], "fr": ["Orion", "Orion."], "de": ["Orion", "Orion."]}
PREFIX = {"pt": ["Ei", "Oi", "Ok", "Fala", "E aí", "Bom dia", "Olá"], "es": ["Oye", "Hola", "Ok"], "en": ["Hey", "Okay", "Hi"],
          "it": ["Ehi", "Ciao"], "fr": ["Salut", "Dis"], "de": ["Hallo", "Hey"]}
CMD = {"pt": ["abre o navegador", "que horas são", "toca uma música", "pausa", "liga a luz", "qual a previsão do tempo", "manda uma mensagem para o João",
              "fecha tudo", "abre o vault", "me lembra amanhã às oito", "resume meu dia", "qual é a próxima reunião", "aumenta o volume", "para"],
       "es": ["abre el navegador", "qué hora es", "pon música"], "en": ["open the browser", "what time is it", "play some music", "stop"],
       "it": ["che ore sono", "apri il browser"], "fr": ["quelle heure est-il", "ouvre le navigateur"], "de": ["wie spät ist es", "öffne den Browser"]}
CONF = {"pt": ["o rio", "ônibus", "orelha", "Oriente", "origem", "oração", "opinião", "horizonte", "Orlando", "Ariel", "região", "religião", "o leão",
               "Brian", "Ryan", "Marion", "Dorian", "Florian", "aviões", "o rim", "Orixá", "orientação", "ouriço", "Ronaldo", "Leon", "irmão", "Orfeu",
               "órfão", "Ione", "Oriana", "o Rino", "Dario", "Mário", "Otávio", "Olívia", "ação", "orar", "Oreo", "ozônio", "o ri", "o rio então",
               "Rio de Janeiro", "ouro", "horário", "operação", "promoção", "Uruguai", "ônix", "o ritmo", "o risco", "o rei", "Corinthians", "aurora",
               "a rua", "o rosto", "o Rian", "Rion", "Ori", "o Ryan", "Lion", "milhão", "camião", "Dion", "Zion", "o ônibus", "o rio Amazonas", "oi Rian"],
        "es": ["oración", "opinión", "Orlando", "el río", "región", "avión", "camión", "Ramón", "Simón", "Marión", "origen", "Ríos", "Oriente"],
        "en": ["onion", "Ryan", "iron", "O'Brien", "Brian", "Ireland", "Oreo", "Marion", "Dorian", "orient", "origin", "lion", "Zion", "union",
               "opinion", "million", "Aaron", "orange", "Orlando", "oh Ryan", "a rion"],
        "it": ["Orione", "oriente", "opinione", "origine", "il rione"], "fr": ["Oriane", "opinion", "origine", "lion", "orient"], "de": ["Orient", "Million", "Iran", "Lion"]}
SENT_PT = (Path(__file__).parent / "frases_pt.txt").read_text(encoding="utf-8").split("\n")
SENT_PT = [s.strip() for s in SENT_PT if s.strip()]

def wf(lang, n=2500):
    from wordfreq import top_n_list
    return [w for w in top_n_list(lang, n) if "rion" not in w and w.isalpha()]
WORDS = {l: wf(l) for l in ["pt", "es", "en", "it", "fr", "de"]}
def random_sentence(lang, rng):
    k = rng.randint(4, 12)
    return " ".join(rng.choice(WORDS[lang]) for _ in range(k))

def render(job):
    path = OUT / job["path"]
    if path.exists():
        return job
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td) / "o.wav"
        e, v, t = job["engine"], job["voice"], job["text"]
        if e == "espeak":
            cmd = ["espeak-ng", "-v", v, "-s", str(job["speed"]), "-p", str(job["pitch"]), "-a", "150", "-w", str(tmp), t]
        elif e == "flite":
            cmd = ["flite", "-voice", v, "-t", t, "-o", str(tmp)]
        else:
            cmd = ["pico2wave", "-l", v, "-w", str(tmp), t]
        r = subprocess.run(cmd, capture_output=True, timeout=60)
        if r.returncode or not tmp.exists():
            return None
        if job["kind"] == "pos" and v.startswith("mb-"):
            # Voz MBROLA sem o difone troca o trecho por silêncio ("oo-r unknown, replaced with _-_"):
            # o "Orion" sai cortado e ensinaria o modelo errado. Só a transição final para o silêncio passa.
            avisos = [l for l in r.stderr.decode(errors="replace").splitlines() if "unknown, replaced" in l]
            if any(not re.search(r"\S+-_ unknown", l) for l in avisos):
                return None
        a, sr = sf.read(tmp, dtype="float32")
    if a.ndim > 1:
        a = a.mean(1)
    if sr != 16000:
        g = np.gcd(16000, sr); a = resample_poly(a, 16000 // g, sr // g).astype(np.float32)
    if e != "espeak" and job.get("tempo", 1.0) != 1.0:
        f = job["tempo"]; a = resample_poly(a, int(round(100 * f)), 100).astype(np.float32)  # muda tom e duração juntos
    act = np.flatnonzero(np.abs(a) > 0.01 * max(1e-6, np.abs(a).max()) * 3)
    if not len(act):
        return None
    a = a[max(0, act[0] - 160): act[-1] + 160]
    if len(a) < 1600:
        return None
    sf.write(path, a, 16000, subtype="PCM_16")
    job["seconds"] = len(a) / 16000
    return job

def jobs():
    rng = random.Random(11)
    out = []
    def add(split, engine, voice, lang, kind, text, **kw):
        key = hashlib.sha1(f"{engine}|{voice}|{text}|{kw}".encode()).hexdigest()[:12]
        out.append(dict(split=split, engine=engine, voice=voice, lang=lang, kind=kind, text=text,
                        speaker=f"{engine}:{voice.split('+')[-1]}", path=f"{split}/{kind}/{engine}-{key}.wav", **kw))
    for split, n_rep in [("train", 1), ("validation", 1), ("test", 1)]:
        voices = []
        for var in ESPEAK[split]:
            for lang, base in [("pt", "pt-br"), ("en", "en-us"), ("es", "es")]:
                if lang != "pt" and rng.random() > 0.3:
                    continue
                voices.append(("espeak", f"{base}+{var}", lang))
        voices += [("espeak", v, l) for v, l in MBROLA[split]]
        voices += [("flite", v, "en") for v in FLITE[split]]
        voices += [("pico", v, l) for v, l in PICO[split]]
        for engine, voice, lang in voices:
            espeak = engine == "espeak"
            # Vozes de difones gravados (MBROLA, flite, pico) soam mais como gente que as formantes do
            # espeak; ganham mais variações de velocidade e tom para pesar igual no treino.
            natural = engine != "espeak" or voice.startswith("mb-")
            nparams = 14 if voice.startswith("mb-") else 8 if natural else 4
            params = []
            for _ in range(nparams):
                if espeak:
                    params.append(dict(speed=rng.randint(115, 230), pitch=rng.randint(15, 85)))
                else:
                    params.append(dict(tempo=rng.choice([0.85, 0.9, 0.95, 1.0, 1.0, 1.05, 1.1, 1.15])))
            for p in params:
                for t in POS[lang]:
                    add(split, engine, voice, lang, "pos", t, **p)
            p0 = params[0]
            for t in PREFIX[lang]:
                add(split, engine, voice, lang, "prefix", t, **p0)
            for t in CMD[lang]:
                add(split, engine, voice, lang, "cmd", t, **rng.choice(params))
            for t in CONF[lang]:
                add(split, engine, voice, lang, "conf", t, **rng.choice(params))
            nsent = 60 if lang == "pt" else 15
            for i in range(nsent):
                if lang == "pt" and i < 40:
                    t = rng.choice(SENT_PT)
                else:
                    t = random_sentence(lang, rng)
                add(split, engine, voice, lang, "sent", t, **rng.choice(params))
    return out

def extra_jobs():
    """Mais frases negativas (sequências de palavras frequentes e frases prontas) para medir falso/h."""
    rng = random.Random(23)
    out = []
    per = {"train": 120, "validation": 200, "test": 400}
    for split in ["train", "validation", "test"]:
        voices = [("espeak", f"pt-br+{v}", "pt") for v in ESPEAK[split]] + [("espeak", v, l) for v, l in MBROLA[split]]
        voices += [("flite", v, "en") for v in FLITE[split]] + [("pico", v, l) for v, l in PICO[split]]
        for engine, voice, lang in voices:
            for i in range(per[split]):
                t = rng.choice(SENT_PT) if (lang == "pt" and rng.random() < 0.25) else random_sentence(lang, rng)
                p = dict(speed=rng.randint(120, 220), pitch=rng.randint(15, 85)) if engine == "espeak" else dict(tempo=rng.choice([0.9, 1.0, 1.1]))
                key = hashlib.sha1(f"x|{engine}|{voice}|{t}|{p}".encode()).hexdigest()[:12]
                out.append(dict(split=split, engine=engine, voice=voice, lang=lang, kind="sent", text=t,
                                speaker=f"{engine}:{voice.split('+')[-1]}", path=f"{split}/sent/x-{engine}-{key}.wav", **p))
    return out

def run(extra: bool):
    js = extra_jobs() if extra else jobs()
    print(len(js), "falas", flush=True)
    with Pool(4) as p:
        done = [j for j in p.imap_unordered(render, js, chunksize=16) if j]
    seen = {}
    for j in done:
        j["seconds"] = sf.info(OUT / j["path"]).duration
        seen[j["path"]] = j
    with open(OUT / ("manifest_extra.jsonl" if extra else "manifest.jsonl"), "w", encoding="utf-8") as f:
        for j in seen.values():
            f.write(json.dumps(j, ensure_ascii=False) + "\n")
    return len(seen)
