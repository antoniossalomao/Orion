//! Commit em que o Orion foi compilado (`ORION_GIT_SHA`), para a fila de automelhoria ler o trecho exato da
//! evidência do app em uso (F26.01, ADR 0010). No CI vem do `GITHUB_SHA`; fora dele, do `git rev-parse`.
//! Sem Git, fica sem commit e a fila marca o trecho como aproximado.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for f in [".git/HEAD", ".git/index"] {
        let p = raiz.join(f);
        if p.exists() {
            println!("cargo:rerun-if-changed={}", p.display());
        }
    }
    let sha = std::env::var("GITHUB_SHA").ok().filter(|s| valido(s)).or_else(|| {
        let o = Command::new("git").arg("-C").arg(&raiz).args(["rev-parse", "HEAD"]).output().ok()?;
        let s = String::from_utf8(o.stdout).ok()?.trim().to_string();
        (o.status.success() && valido(&s)).then_some(s)
    });
    if let Some(s) = sha {
        println!("cargo:rustc-env=ORION_GIT_SHA={s}");
    }
}

fn valido(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
