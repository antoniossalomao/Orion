#!/usr/bin/env python3
"""Prepara o repositório para publicar uma versão nova (F27.04). Não cria tag nem release.

Uso: python scripts/preparar_versao.py 2.0.0 [--data 2027-01-15] [--titulo "2.0"]

O que faz, tudo no working tree (você revisa, commita e abre o PR):
  1. `version` de `[workspace.package]` em Orion_Rust/Cargo.toml e o Cargo.lock (via `cargo metadata`).
  2. CHANGELOG.md: a seção `[Não lançado]` vira `[versão] — data`, nasce uma `[Não lançado]` vazia
     e os links do fim passam a comparar com a tag nova.
  3. O selo de versão do README.md.
Depois do merge, a tag `v<versão>` no commit da main dispara o release.yml (Windows e macOS).
"""
from __future__ import annotations

import argparse
import datetime as dt
import re
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
CARGO = RAIZ / "Orion_Rust" / "Cargo.toml"
CHANGELOG = RAIZ / "CHANGELOG.md"
README = RAIZ / "README.md"
REPO = "https://github.com/antoniossalomao/Orion"


def versao_atual(texto: str) -> str:
    bloco = re.search(r"^\[workspace\.package\]\n(.*?)(?=^\[)", texto, re.S | re.M)
    if not bloco:
        sys.exit("Orion_Rust/Cargo.toml sem [workspace.package]")
    m = re.search(r'^version\s*=\s*"([^"]+)"', bloco.group(1), re.M)
    if not m:
        sys.exit("[workspace.package] sem version")
    return m.group(1)


def trocar_cargo(texto: str, nova: str) -> str:
    def troca(bloco: re.Match) -> str:
        return re.sub(r'^version\s*=\s*"[^"]+"', f'version = "{nova}"', bloco.group(0), count=1, flags=re.M)

    return re.sub(r"^\[workspace\.package\]\n.*?(?=^\[)", troca, texto, count=1, flags=re.S | re.M)


def trocar_changelog(texto: str, anterior: str, nova: str, data: str, titulo: str) -> str:
    if f"## [{nova}]" in texto:
        sys.exit(f"CHANGELOG.md já tem a seção [{nova}]")
    if "## [Não lançado]" not in texto:
        sys.exit("CHANGELOG.md sem a seção [Não lançado]")
    cabecalho = f"## [{nova}] — {data}" + (f" · {titulo}" if titulo else "")
    texto = texto.replace("## [Não lançado]", f"## [Não lançado]\n\n{cabecalho}", 1)
    link_novo = f"[Não lançado]: {REPO}/compare/v{nova}...HEAD\n[{nova}]: {REPO}/compare/v{anterior}...v{nova}"
    texto, n = re.subn(r"^\[Não lançado\]: .*$", link_novo, texto, count=1, flags=re.M)
    if n == 0:
        texto = texto.rstrip("\n") + "\n" + link_novo + "\n"
    return texto


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("versao", help="ex.: 2.0.0")
    p.add_argument("--data", default=dt.date.today().isoformat(), help="data da seção no CHANGELOG (AAAA-MM-DD)")
    p.add_argument("--titulo", default="", help='nome curto depois da data, ex.: "2.0"')
    a = p.parse_args()
    if not re.fullmatch(r"\d+(\.\d+){0,3}", a.versao):
        sys.exit(f"versão inválida: {a.versao} (use números, ex.: 2.0.0)")
    dt.date.fromisoformat(a.data)

    cargo = CARGO.read_text(encoding="utf-8")
    anterior = versao_atual(cargo)
    if anterior == a.versao:
        sys.exit(f"o Cargo.toml já está em {anterior}")
    CARGO.write_text(trocar_cargo(cargo, a.versao), encoding="utf-8")
    # o Cargo.lock acompanha a versão dos crates do workspace
    subprocess.run(["cargo", "metadata", "--format-version", "1", "--offline"], cwd=CARGO.parent, check=True, stdout=subprocess.DEVNULL)

    CHANGELOG.write_text(trocar_changelog(CHANGELOG.read_text(encoding="utf-8"), anterior, a.versao, a.data, a.titulo), encoding="utf-8")

    readme = README.read_text(encoding="utf-8")
    selo = a.versao.replace("-", "--")
    readme = re.sub(r"vers%C3%A3o-[0-9.]+-", f"vers%C3%A3o-{selo}-", readme, count=1)
    readme = re.sub(r'alt="Versão [0-9.]+"', f'alt="Versão {a.versao}"', readme, count=1)
    README.write_text(readme, encoding="utf-8")

    print(f"versão {anterior} → {a.versao}")
    print("Revise com `git diff`, rode `cargo check --locked` e abra o PR.")
    print(f"Depois do merge: git tag v{a.versao} <commit da main> && git push origin v{a.versao}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
