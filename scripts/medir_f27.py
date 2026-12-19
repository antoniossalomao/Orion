"""F27.02 e F27.03 no Linux: prova do modo offline e medição de latência e consumo.

Sobe o `orion serve` (build de release com `--features orion-server/http`) numa pasta de dados
descartável, com o LLM falso (`scripts/mock_llm.py`) em loopback no papel do modelo local, e mede:

- abertura: do processo até `/health` responder;
- memória (RSS) e CPU parado, logo depois de abrir, depois de N conversas e parado de novo;
- latência do chat: até o primeiro texto e até o fim, com o LLM respondendo na hora (o que sobra é
  o tempo do próprio Orion: política, memória, banco, prompt).

Com `--strace`, roda o Orion dentro do `strace -f -e trace=connect,sendto,sendmsg` e conta toda
conexão que não é loopback nem soquete local. Três cenários:

  offline-local   ORION_OFFLINE=true, modelo local (LLM falso em loopback) e um vault com remoto
  nuvem           sem offline, provedor e remoto do vault num endereço de teste (192.0.2.1, TEST-NET,
                  que não leva a ninguém): mostra que o strace enxerga a tentativa
  offline-nuvem   o cenário "nuvem" com ORION_OFFLINE=true: nenhuma tentativa

Uso:
  python3 scripts/medir_f27.py --orion Orion_Rust/target/release/orion [--turnos 20] [--strace]

Só biblioteca padrão. Não substitui a medição no Windows (roteiro em docs/testes/2026-12-19).
"""
import argparse, json, os, re, secrets, shutil, socket, subprocess, sys, tempfile, time, urllib.request

AQUI = os.path.dirname(os.path.abspath(__file__))
LOOPBACK4 = re.compile(r'inet_addr\("127\.')
CONECTA = re.compile(r'(connect|sendto|sendmsg)\(\d+, .*?sa_family=(AF_INET6?)')
ENDERECO4 = re.compile(r'inet_addr\("([0-9.]+)"\)')
ENDERECO6 = re.compile(r'inet_pton\(AF_INET6, "([0-9a-fA-F:.]+)"')
PORTA = re.compile(r'sin6?_port=htons\((\d+)\)')


def porta_livre():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def esperar(url, token, limite=60.0):
    inicio = time.monotonic()
    while time.monotonic() - inicio < limite:
        try:
            req = urllib.request.Request(url, headers={"Authorization": f"Bearer {token}"})
            with urllib.request.urlopen(req, timeout=2) as r:
                if r.status == 200:
                    return time.monotonic() - inicio
        except Exception:
            time.sleep(0.05)
    raise RuntimeError(f"{url} não respondeu em {limite}s")


def pid_do_orion(proc):
    """Com strace, o processo filho é o Orion; sem strace, é o próprio."""
    if proc.args[0] != "strace":
        return proc.pid
    for _ in range(100):
        try:
            filhos = open(f"/proc/{proc.pid}/task/{proc.pid}/children").read().split()
            if filhos:
                return int(filhos[0])
        except OSError:
            pass
        time.sleep(0.05)
    return proc.pid


def rss_mb(pid):
    campos = dict(l.split(":", 1) for l in open(f"/proc/{pid}/status") if ":" in l)
    return int(campos["VmRSS"].split()[0]) / 1024, int(campos["VmHWM"].split()[0]) / 1024


def cpu_s(pid):
    p = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(p[11]) + int(p[12])) / os.sysconf("SC_CLK_TCK")


def cpu_parado(pid, segundos):
    a = cpu_s(pid)
    time.sleep(segundos)
    return 100.0 * (cpu_s(pid) - a) / segundos


def conversar(base, token, texto):
    corpo = json.dumps({"texto": texto, "canal": "web"}).encode()
    req = urllib.request.Request(f"{base}/chat", data=corpo, method="POST", headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"})
    inicio = time.monotonic()
    primeiro = None
    recebido = b""
    with urllib.request.urlopen(req, timeout=120) as r:
        while True:
            pedaco = r.read1(65536) if hasattr(r, "read1") else r.read(65536)
            if not pedaco:
                break
            recebido += pedaco
            if primeiro is None and b'"text"' in recebido:
                primeiro = time.monotonic() - inicio
    total = time.monotonic() - inicio
    if primeiro is None:
        raise RuntimeError("a resposta não trouxe texto: " + recebido[:200].decode(errors="replace"))
    return primeiro, total, recebido


def vault_com_remoto(pasta, remoto):
    os.makedirs(pasta, exist_ok=True)
    git = shutil.which("git") or "git"
    env = {"PATH": os.environ.get("PATH", ""), "HOME": pasta, "GIT_CONFIG_NOSYSTEM": "1"}
    subprocess.run([git, "init", "-q", "-b", "main", pasta], check=True, env=env)
    with open(os.path.join(pasta, "nota.md"), "w") as f:
        f.write("# nota\n")
    subprocess.run([git, "-C", pasta, "add", "."], check=True, env=env)
    subprocess.run([git, "-C", pasta, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "i"], check=True, env=env)
    subprocess.run([git, "-C", pasta, "remote", "add", "origin", remoto], check=True, env=env)


def rodar(orion, cenario, turnos, com_strace, parado_s):
    tmp = tempfile.mkdtemp(prefix=f"orion-f27-{cenario}-")
    token = secrets.token_hex(24)
    porta, porta_mock = porta_livre(), porta_livre()
    mock = subprocess.Popen([sys.executable, os.path.join(AQUI, "mock_llm.py"), str(porta_mock)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    vault = os.path.join(tmp, "vault")
    env = {
        "PATH": os.environ.get("PATH", ""), "HOME": tmp, "LANG": "C.UTF-8",
        "ORION_DATA_DIR": os.path.join(tmp, "dados"), "ORION_ADMIN_TOKEN": token, "ORION_PORT": str(porta),
        "ORION_VAULT_DIR": vault, "ORION_GATEWAY_MODEL": "mock",
    }
    if cenario == "offline-local":
        env.update({"ORION_OFFLINE": "true", "ORION_GATEWAY_URL": f"http://127.0.0.1:{porta_mock}/v1"})
        vault_com_remoto(vault, "http://192.0.2.1:9/vault.git")
    elif cenario == "nuvem":
        env.update({"ORION_GATEWAY_URL": "http://192.0.2.1:9/v1", "ORION_GATEWAY_API_KEY": "teste"})
        vault_com_remoto(vault, "http://192.0.2.1:9/vault.git")
    elif cenario == "offline-nuvem":
        env.update({"ORION_OFFLINE": "true", "ORION_GATEWAY_URL": "http://192.0.2.1:9/v1", "ORION_GATEWAY_API_KEY": "teste"})
        vault_com_remoto(vault, "http://192.0.2.1:9/vault.git")
    else:  # medida: só o modelo local, sem vault
        env.update({"ORION_GATEWAY_URL": f"http://127.0.0.1:{porta_mock}/v1"})
    rastro = os.path.join(tmp, "strace.txt")
    argv = [orion, "serve"]
    if com_strace:
        argv = ["strace", "-f", "-qq", "-s", "0", "-e", "trace=connect,sendto,sendmsg", "-o", rastro] + argv
    inicio = time.monotonic()
    proc = subprocess.Popen(argv, env=env, stdout=open(os.path.join(tmp, "saida.log"), "w"), stderr=subprocess.STDOUT)
    r = {"cenario": cenario}
    try:
        base = f"http://127.0.0.1:{porta}"
        esperar(f"{base}/health", token)
        r["abertura_s"] = round(time.monotonic() - inicio, 3)
        pid = pid_do_orion(proc)
        time.sleep(2)
        r["rss_aberto_mb"] = round(rss_mb(pid)[0], 1)
        r["cpu_parado_aberto_pct"] = round(cpu_parado(pid, parado_s), 2)
        latencias, totais, falhas = [], [], 0
        for i in range(turnos):
            try:
                p, t, _ = conversar(base, token, f"oi, tudo bem? pergunta {i}")
                latencias.append(p)
                totais.append(t)
            except Exception as e:
                falhas += 1
                r.setdefault("erro_chat", str(e)[:200])
        if latencias:
            latencias.sort()
            totais.sort()
            r["chat_turnos"] = len(latencias)
            r["chat_primeiro_texto_ms_mediana"] = round(1000 * latencias[len(latencias) // 2], 1)
            r["chat_primeiro_texto_ms_p95"] = round(1000 * latencias[min(len(latencias) - 1, int(len(latencias) * 0.95))], 1)
            r["chat_total_ms_mediana"] = round(1000 * totais[len(totais) // 2], 1)
        r["chat_falhas"] = falhas
        r["rss_depois_chat_mb"], r["rss_pico_mb"] = (round(x, 1) for x in rss_mb(pid))
        r["cpu_parado_depois_pct"] = round(cpu_parado(pid, parado_s), 2)
        # o laço do vault começa ao abrir; dá tempo para a primeira sincronização tentar
        time.sleep(3)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=20)
        except subprocess.TimeoutExpired:
            proc.kill()
        mock.terminate()
    if com_strace:
        fora, locais = [], 0
        for linha in open(rastro, errors="replace"):
            m = CONECTA.search(linha)
            if not m:
                continue
            if m.group(2) == "AF_INET":
                ip = (ENDERECO4.search(linha) or [None, ""])[1]
                if ip.startswith("127."):
                    locais += 1
                    continue
            else:
                ip = (ENDERECO6.search(linha) or [None, ""])[1]
                if ip in ("::1", "::ffff:127.0.0.1"):
                    locais += 1
                    continue
            porta_m = PORTA.search(linha)
            fora.append(f"{ip}:{porta_m.group(1) if porta_m else '?'}")
        r["conexoes_loopback"] = locais
        r["conexoes_para_fora"] = len(fora)
        r["destinos_para_fora"] = sorted(set(fora))
    shutil.rmtree(tmp, ignore_errors=True)
    return r


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--orion", required=True)
    ap.add_argument("--turnos", type=int, default=20)
    ap.add_argument("--parado", type=float, default=10.0, help="segundos de medição de CPU parado")
    ap.add_argument("--strace", action="store_true")
    a = ap.parse_args()
    resultados = []
    if a.strace:
        for c in ("offline-local", "nuvem", "offline-nuvem"):
            resultados.append(rodar(a.orion, c, min(a.turnos, 3), True, 2.0))
    else:
        resultados.append(rodar(a.orion, "medida", a.turnos, False, a.parado))
    print(json.dumps(resultados, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
