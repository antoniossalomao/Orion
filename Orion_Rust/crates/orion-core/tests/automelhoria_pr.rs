//! F26.02 de ponta a ponta: repositório de verdade (remoto local), crate de verdade compilado pelo cargo,
//! gerador e GitHub de mentira. Cada caso prova uma regra que decide se o PR abre.

use orion_core::automelhoria_pr::gerador::{ErroGerador, Gerador};
use orion_core::automelhoria_pr::git::Git;
use orion_core::automelhoria_pr::regras::Categoria;
use orion_core::automelhoria_pr::fotografo::Cena;
use orion_core::automelhoria_pr::{Config, Fotografo, Interrupcao, Item, Motor, Publicador, Resultado};
use parking_lot::Mutex;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// O motor roda um item por vez no processo inteiro; os casos daqui também.
static SERIAL: Mutex<()> = Mutex::new(());

const LIB: &str = "pub fn dobro(x: i32) -> i32 {
    x + x + 1
}

pub fn sem_uso(x: i32) -> i32 {
    let y = x * 3;
    y - x
}

pub fn espera() {
    std::thread::sleep(std::time::Duration::from_millis(20));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positivo() {
        assert!(dobro(3) > 0);
    }
}
";

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main", "-c", "commit.gpgsign=false"]).args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// Remoto (`origin.git`) com o workspace mínimo do Orion e o crate `demo`.
fn remoto(raiz: &Path, main: Option<&str>) -> PathBuf {
    let semente = raiz.join("semente");
    let ws = semente.join("Orion_Rust");
    std::fs::create_dir_all(ws.join("crates/demo/src")).unwrap();
    std::fs::write(ws.join("Cargo.toml"), "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n").unwrap();
    std::fs::write(ws.join("crates/demo/Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
    std::fs::write(ws.join("crates/demo/src/lib.rs"), LIB).unwrap();
    if let Some(m) = main {
        std::fs::write(ws.join("crates/demo/src/main.rs"), m).unwrap();
    }
    let o = Command::new("cargo").args(["generate-lockfile", "--offline"]).current_dir(&ws).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    git(&semente, &["init", "-q"]);
    git(&semente, &["add", "-A"]);
    git(&semente, &["commit", "-qm", "base"]);
    let bare = raiz.join("origin.git");
    git(raiz, &["clone", "-q", "--bare", semente.to_str().unwrap(), bare.to_str().unwrap()]);
    bare
}

/// Cada chamada ao gerador aplica o próximo passo (escreve arquivos na área isolada).
type Passo = Box<dyn Fn(&Path) + Send + Sync>;
struct GeradorFalso {
    passos: Mutex<Vec<Passo>>,
    pedidos: Mutex<Vec<String>>,
}
impl Gerador for GeradorFalso {
    fn editar(&self, arvore: &Path, instrucoes: &str, _parar: &dyn Interrupcao) -> Result<(), ErroGerador> {
        self.pedidos.lock().push(instrucoes.to_string());
        let mut p = self.passos.lock();
        if p.is_empty() {
            return Err(ErroGerador::Falhou("sem passo".into()));
        }
        (p.remove(0))(arvore);
        Ok(())
    }
    fn nome(&self) -> String {
        "gerador de teste".into()
    }
}

fn gerador(passos: Vec<Passo>) -> Arc<GeradorFalso> {
    Arc::new(GeradorFalso { passos: Mutex::new(passos), pedidos: Mutex::new(vec![]) })
}

fn trocar(de: &'static str, para: &'static str) -> Passo {
    Box::new(move |arvore: &Path| {
        let f = arvore.join("Orion_Rust/crates/demo/src/lib.rs");
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.contains(de), "trecho {de:?} não está no arquivo");
        std::fs::write(&f, t.replacen(de, para, 1)).unwrap();
    })
}

/// Teste novo no fim do `mod tests`.
fn teste(corpo: &'static str) -> Passo {
    trocar("        assert!(dobro(3) > 0);\n    }\n", Box::leak(format!("        assert!(dobro(3) > 0);\n    }}\n\n{corpo}").into_boxed_str()))
}

#[derive(Default)]
struct GithubFalso {
    abertos: Mutex<Vec<(String, String, String)>>,
}
impl Publicador for GithubFalso {
    fn prs_abertos(&self) -> Result<Vec<String>, String> {
        Ok(self.abertos.lock().iter().map(|(_, _, h)| h.clone()).collect())
    }
    fn abrir(&self, titulo: &str, corpo: &str, head: &str, _base: &str) -> Result<(u64, String), String> {
        let mut a = self.abertos.lock();
        a.push((titulo.into(), corpo.into(), head.into()));
        Ok((a.len() as u64, format!("https://github.com/o/r/pull/{}", a.len())))
    }
}

struct Chave(AtomicBool);
impl Interrupcao for Chave {
    fn motivo(&self) -> Option<String> {
        self.0.load(Ordering::SeqCst).then(|| "você precisou do PC".into())
    }
}

struct Cenario {
    _d: tempfile::TempDir,
    bare: PathBuf,
    pasta: PathBuf,
    github: Arc<GithubFalso>,
    chave: Arc<Chave>,
}

fn cenario() -> Cenario {
    cenario_com(None)
}

fn cenario_com(main: Option<&str>) -> Cenario {
    let d = tempfile::tempdir().unwrap();
    let bare = remoto(d.path(), main);
    let pasta = d.path().join("dados").join("automelhoria");
    Cenario { bare, pasta, github: Arc::new(GithubFalso::default()), chave: Arc::new(Chave(AtomicBool::new(false))), _d: d }
}

impl Cenario {
    fn motor(&self, g: Arc<GeradorFalso>, fotografo: Option<Arc<dyn Fotografo>>) -> Motor {
        let mut cfg = Config::padrao(self.pasta.clone());
        cfg.url_repo = self.bare.to_string_lossy().into_owned();
        cfg.jobs = 2;
        Motor::new(cfg, Git::achar().unwrap(), g, self.github.clone(), fotografo, self.chave.clone())
    }
}

fn item(c: Categoria) -> Item {
    Item { id: "a1".into(), categoria: c, titulo: "Dobro soma um a mais".into(), descricao: "dobro(2) devolve 5 em vez de 4.".into(), arquivos: vec!["Orion_Rust/crates/demo/src/lib.rs".into()] }
}

const TESTE_DOBRO: &str = "    #[test]\n    fn dobro_de_dois_e_quatro() {\n        assert_eq!(dobro(2), 4);\n    }\n";

#[test]
fn caminho_feliz_abre_pr_com_teste_que_falha_antes_e_passa_depois() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![teste(TESTE_DOBRO), trocar("    x + x + 1\n", "    x + x\n")]);
    let r = c.motor(g.clone(), None).rodar(&item(Categoria::Codigo));
    let Resultado::Aberto { numero, branch, .. } = &r else { panic!("{r:?}") };
    assert_eq!((*numero, branch.as_str()), (1, "orion/automelhoria/codigo-a1"));

    let (titulo, corpo, _) = c.github.abertos.lock()[0].clone();
    assert_eq!(titulo, "Automelhoria (código): Dobro soma um a mais");
    for parte in ["tests::dobro_de_dois_e_quatro", "falhou 2 de 2", "passou 3 de 3", "Commit 1, só o teste", "clippy", "O merge é seu"] {
        assert!(corpo.contains(parte), "{parte}\n{corpo}");
    }
    // o pedido isola o item e o segundo pedido cita o teste
    let pedidos = g.pedidos.lock();
    assert!(pedidos[0].contains("<item>") && pedidos[1].contains("tests::dobro_de_dois_e_quatro"));

    // no remoto: dois commits em cima da main, só o teste e depois só a correção
    let log = git(&c.bare, &["log", "--format=%s", "main..orion/automelhoria/codigo-a1"]);
    assert_eq!(log.lines().collect::<Vec<_>>(), ["Dobro soma um a mais", "Teste: Dobro soma um a mais"]);
    let autor = git(&c.bare, &["log", "-1", "--format=%an <%ae>", "orion/automelhoria/codigo-a1"]);
    assert_eq!(autor.trim(), "Orion (automelhoria) <automelhoria@orion.invalid>");

    // a área isolada sumiu e o registro guardou o resultado, sem o texto do item
    assert!(!c.pasta.join("arvores").join("a1").exists());
    let reg = std::fs::read_to_string(c.pasta.join("execucoes.jsonl")).unwrap();
    assert!(reg.contains("\"resultado\":\"aberto\"") && !reg.contains("dobro(2) devolve"));

    // o mesmo item de novo: PR já aberto
    let r2 = c.motor(gerador(vec![]), None).rodar(&item(Categoria::Codigo));
    assert!(matches!(&r2, Resultado::Descartado { motivo, .. } if motivo.contains("já existe um PR")), "{r2:?}");
}

#[test]
fn teste_que_ja_passa_nao_prova_nada() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![teste("    #[test]\n    fn dobro_de_zero_e_um() {\n        assert_eq!(dobro(0), 1);\n    }\n")]);
    let r = c.motor(g, None).rodar(&item(Categoria::Codigo));
    assert!(matches!(&r, Resultado::Descartado { etapa: "teste", motivo } if motivo.contains("já passa")), "{r:?}");
    assert!(c.github.abertos.lock().is_empty());
    assert!(git(&c.bare, &["branch", "--list", "orion/*"]).trim().is_empty(), "nada foi enviado");
}

#[test]
fn correcao_que_mexe_no_teste_e_descartada() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![teste(TESTE_DOBRO), trocar("assert_eq!(dobro(2), 4);", "assert_eq!(dobro(2), 5);")]);
    let r = c.motor(g, None).rodar(&item(Categoria::Codigo));
    assert!(matches!(&r, Resultado::Descartado { etapa: "correção", motivo } if motivo.contains("mexeu num teste")), "{r:?}");
}

#[test]
fn correcao_que_quebra_outro_teste_e_descartada() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![teste(TESTE_DOBRO), trocar("    x + x + 1\n", "    if x == 3 { -1 } else { x + x }\n")]);
    let r = c.motor(g, None).rodar(&item(Categoria::Codigo));
    assert!(matches!(&r, Resultado::Descartado { etapa: "suíte", motivo } if motivo.contains("tests::positivo")), "{r:?}");
}

#[test]
fn parada_da_f26_03_interrompe_e_nada_sai() {
    let _s = SERIAL.lock();
    let c = cenario();
    let chave = c.chave.clone();
    // o pedido de parada chega enquanto o gerador escreve o teste: o cargo seguinte nem roda
    let passo: Box<dyn Fn(&Path) + Send + Sync> = Box::new(move |a: &Path| {
        teste(TESTE_DOBRO)(a);
        chave.0.store(true, Ordering::SeqCst);
    });
    let r = c.motor(gerador(vec![passo]), None).rodar(&item(Categoria::Codigo));
    assert_eq!(r, Resultado::Interrompido { motivo: "você precisou do PC".into() });
    assert!(c.github.abertos.lock().is_empty());
    assert!(!c.pasta.join("arvores").join("a1").exists(), "a área isolada é limpa mesmo parando");
}

#[test]
fn limpeza_preserva_comportamento_e_abre_pr() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![trocar("pub fn sem_uso(x: i32) -> i32 {\n    let y = x * 3;\n    y - x\n}\n\n", "")]);
    let r = c.motor(g, None).rodar(&item(Categoria::Limpeza));
    assert!(matches!(r, Resultado::Aberto { .. }), "{r:?}");
    let corpo = c.github.abertos.lock()[0].1.clone();
    assert!(corpo.contains("Comportamento preservado") && corpo.contains("+0 −5"), "{corpo}");
}

#[test]
fn front_end_sem_fotografo_nem_comeca() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![]);
    let r = c.motor(g.clone(), None).rodar(&item(Categoria::FrontEnd));
    assert!(matches!(&r, Resultado::Descartado { etapa: "item", motivo } if motivo.contains("prints")), "{r:?}");
    assert!(g.pedidos.lock().is_empty(), "nenhuma chamada de CLI gasta");
}

/// Roda o binário de verdade de cada lado e pinta a saída dele: a foto só muda se o programa mudou.
struct FotografoFalso;
impl Fotografo for FotografoFalso {
    fn cenas(&self, crates: &BTreeSet<String>) -> Vec<Cena> {
        assert!(crates.contains("demo"));
        ["2", "0"].map(|n| Cena { pacote: "demo".into(), args: vec![n.into()], nome: format!("demo {n}") }).to_vec()
    }
    fn fotografar(&self, exe: &Path, cena: &Cena, env: &HashMap<String, String>, _parar: &dyn Interrupcao) -> Result<image::RgbImage, String> {
        let o = Command::new(exe).args(&cena.args).env_clear().envs(env).output().map_err(|e| e.to_string())?;
        let v: u8 = String::from_utf8_lossy(&o.stdout).trim().parse().map_err(|_| "sem saída".to_string())?;
        Ok(image::RgbImage::from_pixel(8, 8, image::Rgb([v; 3])))
    }
}

/// O `demo` ganha um binário que imprime `dobro(n) * 20`.
const MAIN: &str = "fn main() {\n    let n: i32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(0);\n    println!(\"{}\", demo::dobro(n) * 20);\n}\n";

#[test]
fn front_end_com_prints_publica_as_imagens_fora_do_diff() {
    let _s = SERIAL.lock();
    let c = cenario_com(Some(MAIN));
    // dobro(2) muda de 5 para 4; dobro(0) continua 1
    let g = gerador(vec![trocar("    x + x + 1\n", "    if x == 2 { 4 } else { x + x + 1 }\n")]);
    let r = c.motor(g, Some(Arc::new(FotografoFalso))).rodar(&item(Categoria::FrontEnd));
    assert!(matches!(r, Resultado::Aberto { .. }), "{r:?}");
    let corpo = c.github.abertos.lock()[0].1.clone();
    assert!(corpo.contains("aparece em 1 de 2 telas") && corpo.contains("\ndemo 2\n") && !corpo.contains("demo 0"), "{corpo}");
    assert!(corpo.contains("| Antes | Depois |") && corpo.contains("antes-0.png"), "{corpo}");
    let imagens = git(&c.bare, &["ls-tree", "--name-only", "orion/automelhoria-prints/a1"]);
    assert_eq!(imagens.lines().collect::<Vec<_>>(), ["antes-0.png", "depois-0.png"], "só a tela que mudou");
    let no_pr = git(&c.bare, &["diff", "--name-only", "main", "orion/automelhoria/front-end-a1"]);
    assert_eq!(no_pr.trim(), "Orion_Rust/crates/demo/src/lib.rs", "os prints não entram no diff do PR");
}

#[test]
fn front_end_que_nao_aparece_em_tela_nenhuma_e_descartado() {
    let _s = SERIAL.lock();
    let c = cenario_com(Some(MAIN));
    let g = gerador(vec![trocar("    x + x + 1\n", "    x + x + 1 // rótulo\n")]);
    let r = c.motor(g, Some(Arc::new(FotografoFalso))).rodar(&item(Categoria::FrontEnd));
    assert!(matches!(&r, Resultado::Descartado { etapa: "prints", motivo } if motivo.contains("nenhuma das 2 telas")), "{r:?}");
    assert!(git(&c.bare, &["branch", "--list", "orion/*"]).trim().is_empty(), "nada foi enviado");
}

#[test]
fn item_com_dado_sensivel_nao_sai_do_computador() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![]);
    let mut it = item(Categoria::Codigo);
    it.descricao = "falha com a chave ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789 no log".into();
    let r = c.motor(g.clone(), None).rodar(&it);
    assert!(matches!(&r, Resultado::Descartado { etapa: "item", motivo } if motivo.contains("dado sensível")), "{r:?}");
    assert!(g.pedidos.lock().is_empty());
}

const MEDIDA: &str = "    #[test]\n    #[ignore]\n    fn medida_espera() {\n        let t = std::time::Instant::now();\n        for _ in 0..10 {\n            espera();\n        }\n        println!(\"ORION_MEDIDA_NS={}\", t.elapsed().as_nanos());\n    }\n";

#[test]
fn performance_com_ganho_claro_abre_pr_com_as_medicoes() {
    // 20 ms → 2 ms dá 90% no papel; o custo do laço deixa a mediana entre 85% e 90%
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![teste(MEDIDA), trocar("from_millis(20)", "from_millis(2)")]);
    let r = c.motor(g, None).rodar(&item(Categoria::Performance));
    assert!(matches!(r, Resultado::Aberto { .. }), "{r:?}");
    let corpo = c.github.abertos.lock()[0].1.clone();
    assert!(corpo.contains("Medição `tests::medida_espera` em `--release`, 7 rodadas") && (corpo.contains("Ganho na mediana: 8") || corpo.contains("Ganho na mediana: 9")), "{corpo}");
}

#[test]
fn performance_sem_ganho_claro_e_descartada() {
    let _s = SERIAL.lock();
    let c = cenario();
    let g = gerador(vec![teste(MEDIDA), trocar("from_millis(20)", "from_millis(19)")]);
    let r = c.motor(g, None).rodar(&item(Categoria::Performance));
    assert!(matches!(&r, Resultado::Descartado { etapa: "medição", motivo } if motivo.contains("sem ganho claro")), "{r:?}");
}
