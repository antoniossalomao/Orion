//! F26.02: o Orion pega um item da fila de automelhoria (F26.01), escreve a mudança numa área isolada,
//! prova que ela está certa e abre um pull request para você aprovar. **Nunca faz merge.**
//!
//! Precisão vem antes de volume: o item só vira PR se passar por todas as regras de [`regras`] e pela
//! prova da categoria (desenho completo em `docs/decisoes/0011-automelhoria-prs.md`):
//!
//! - código, backend, segurança, inteligência e ferramentas: teste novo que falha 2 de 2 vezes antes e
//!   passa 3 de 3 depois, num commit separado da correção;
//! - limpeza: os mesmos testes passam antes e depois, com menos linhas;
//! - performance: medição em `--release` sem sobreposição entre antes e depois, ganho de 10% na mediana;
//! - frameworks: só versão de dependência que já existe, com o workspace inteiro checado e testado;
//! - front end: testes e prints antes e depois de cada tela em que a mudança aparece ([`fotografo`]).
//!
//! Em todas: clippy limpo, o `cargo check` do CI, nenhuma falha nova na suíte dos crates tocados e nada
//! de segredo no diff ou no texto do PR. Tudo roda num clone próprio, com a parada da F26.03 conferida a
//! cada segundo; o que roda no seu PC (testes) não vê `ORION_*`, segredos, seus dados nem o seu `HOME`.
//!
//! O resultado (aberto, descartado com motivo, adiado ou interrompido) vai para a fila e para
//! `<pasta>/execucoes.jsonl`, sem o texto do item.

pub mod agenda;
pub mod cargo_saida;
pub mod diff;
pub mod fonte;
pub mod fotografo;
pub mod gerador;
pub mod git;
pub mod ponte;
pub mod pr;
pub mod processo;
pub mod publicador;
pub mod regras;

use cargo_saida::{Estado, Rodada};
pub use fotografo::Fotografo;
use gerador::{ErroGerador, Gerador};
use git::Git;
use parking_lot::Mutex;
use processo::{Falha, Pedido, Saida};
use regras::{Analise, Categoria, Etapa, Lados, Prova};
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Algo que pede a máquina de volta (F26.03). `Some(motivo)` para tudo na hora.
pub trait Interrupcao: Send + Sync {
    fn motivo(&self) -> Option<String>;
}

/// Nunca interrompe (limpeza depois de parar, testes).
pub struct Nunca;
impl Interrupcao for Nunca {
    fn motivo(&self) -> Option<String> {
        None
    }
}

/// A conversa com o Orion (F13.04) e o modo jogo (F25.05) também pedem a máquina: a automelhoria cede.
impl Interrupcao for crate::preempcao::Preempcao {
    fn motivo(&self) -> Option<String> {
        if self.jogando() {
            return Some("você está jogando".to_string());
        }
        self.conversando().then(|| "você está usando o Orion".to_string())
    }
}

/// Junta várias fontes de parada: a primeira que pedir vence.
pub struct Qualquer(pub Vec<Arc<dyn Interrupcao>>);
impl Interrupcao for Qualquer {
    fn motivo(&self) -> Option<String> {
        self.0.iter().find_map(|i| i.motivo())
    }
}

/// Item da fila, no formato que esta etapa precisa (a F26.01 converte o dela para este).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Letras, números, `-` e `_`, até 40: vira nome de branch e de pasta.
    pub id: String,
    pub categoria: Categoria,
    pub titulo: String,
    pub descricao: String,
    /// Arquivos que o item aponta (dica para o gerador; não restringe nada).
    pub arquivos: Vec<String>,
}

pub const MAX_TITULO: usize = 200;
pub const MAX_DESCRICAO: usize = 4000;

impl Item {
    pub fn validar(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty() && self.id.len() <= 40 && self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !id_ok {
            return Err("id do item inválido".into());
        }
        if self.titulo.trim().is_empty() || self.titulo.chars().count() > MAX_TITULO {
            return Err("título vazio ou longo demais".into());
        }
        if self.descricao.trim().is_empty() || self.descricao.chars().count() > MAX_DESCRICAO {
            return Err("descrição vazia ou longa demais".into());
        }
        Ok(())
    }

    pub fn branch(&self) -> String {
        format!("orion/automelhoria/{}-{}", self.categoria.chave().replace('_', "-"), self.id.to_lowercase())
    }
}

/// Abre o PR no GitHub (ou num servidor de mentira nos testes).
pub trait Publicador: Send + Sync {
    /// Branches dos PRs abertos.
    fn prs_abertos(&self) -> Result<Vec<String>, String>;
    /// Devolve (número, endereço).
    fn abrir(&self, titulo: &str, corpo: &str, head: &str, base: &str) -> Result<(u64, String), String>;
    /// `dono/repo`, para os links dos prints.
    fn slug(&self) -> Option<String> {
        None
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    /// `<dados>/automelhoria`: clone, áreas isoladas, alvo do cargo, caixa de areia e registro.
    pub pasta: PathBuf,
    pub url_repo: String,
    pub base: String,
    pub max_prs_abertos: usize,
    pub prazo_cargo: Duration,
    pub rodadas_antes: u32,
    pub rodadas_depois: u32,
    pub rodadas_medida: u32,
    /// Ganho mínimo da mediana na performance (0,10 = 10%).
    pub melhora_minima: f64,
    /// Núcleos para o cargo (padrão: metade).
    pub jobs: usize,
}

/// Telas no corpo do PR: as que mais mudaram.
pub const MAX_PRINTS: usize = 6;

pub const REPO_PADRAO: &str = "https://github.com/antoniossalomao/Orion";

impl Config {
    pub fn padrao(pasta: PathBuf) -> Self {
        let nucleos = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
        Config {
            pasta,
            url_repo: REPO_PADRAO.into(),
            base: "main".into(),
            max_prs_abertos: 3,
            prazo_cargo: Duration::from_secs(45 * 60),
            rodadas_antes: 2,
            rodadas_depois: 3,
            rodadas_medida: 7,
            melhora_minima: 0.10,
            jobs: (nucleos / 2).max(1),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resultado {
    Aberto { numero: u64, url: String, branch: String },
    /// A mudança não passou: o item sai da fila com o motivo.
    Descartado { etapa: &'static str, motivo: String },
    /// Algo de fora impediu (rede, cota, base vermelha): o item volta para a fila.
    Adiado { motivo: String },
    /// Você precisou do PC (F26.03): o item volta para a fila.
    Interrompido { motivo: String },
}

impl Resultado {
    pub fn estado(&self) -> &'static str {
        match self {
            Resultado::Aberto { .. } => "aberto",
            Resultado::Descartado { .. } => "descartado",
            Resultado::Adiado { .. } => "adiado",
            Resultado::Interrompido { .. } => "interrompido",
        }
    }
    pub fn motivo(&self) -> String {
        match self {
            Resultado::Aberto { numero, .. } => format!("PR #{numero}"),
            Resultado::Descartado { motivo, .. } | Resultado::Adiado { motivo } | Resultado::Interrompido { motivo } => motivo.clone(),
        }
    }
}

/// Fila de onde os itens saem (a F26.01 implementa).
pub trait Fila: Send + Sync {
    fn proximo(&self) -> Option<Item>;
    fn concluir(&self, id: &str, r: &Resultado);
}

static UM_POR_VEZ: Mutex<()> = Mutex::new(());

/// Monta o motor com as peças do Orion: CLI da configuração, GitHub com o token do cofre e a parada que
/// a F26.03 entregar. Sem fotógrafo neste sistema, os itens de front end são descartados.
pub fn motor_do_orion(s: &crate::config::Settings, delegator: Arc<orion_ai::delegate::Delegator>, url_repo: &str, parar: Arc<dyn Interrupcao>, rt: tokio::runtime::Handle) -> Result<Motor, String> {
    let git = Git::achar().ok_or("git não encontrado no PATH")?;
    let publicador = publicador::PublicadorGithub::novo(url_repo, rt).ok_or("o repositório do Orion precisa estar no github.com")?;
    let mut cfg = Config::padrao(s.data_dir.join("automelhoria").join("prs"));
    cfg.url_repo = url_repo.to_string();
    cfg.max_prs_abertos = s.automelhoria_max_prs as usize;
    let g = gerador::GeradorCli { delegator, agente: s.automelhoria_agente.clone() };
    let fotografo = fotografo::FotografoLocal::achar().map(|f| Arc::new(f) as Arc<dyn Fotografo>);
    Ok(Motor::new(cfg, git, Arc::new(g), Arc::new(publicador), fotografo, parar))
}

pub struct Motor {
    pub cfg: Config,
    git: Git,
    gerador: Arc<dyn Gerador>,
    publicador: Arc<dyn Publicador>,
    fotografo: Option<Arc<dyn Fotografo>>,
    parar: Arc<dyn Interrupcao>,
}

/// Erro interno de uma etapa: vira o [`Resultado`].
enum Pare {
    Descarta(&'static str, String),
    Adia(String),
    Interrompe(String),
}

type R<T> = Result<T, Pare>;

fn descarta<T>(etapa: &'static str, m: impl Into<String>) -> R<T> {
    Err(Pare::Descarta(etapa, m.into()))
}

/// Erro de Git ou de processo: parada vira interrupção; o resto adia (o problema não é da mudança).
fn de_infra(parar: &dyn Interrupcao) -> impl Fn(String) -> Pare + '_ {
    move |e| match parar.motivo() {
        Some(m) => Pare::Interrompe(m),
        None => Pare::Adia(e),
    }
}

/// Onde mora cada arquivo de teste novo, para rodar só ele.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Alvo {
    pacote: String,
    args: Vec<String>,
    modulo: Option<String>,
}

impl Motor {
    pub fn new(cfg: Config, git: Git, gerador: Arc<dyn Gerador>, publicador: Arc<dyn Publicador>, fotografo: Option<Arc<dyn Fotografo>>, parar: Arc<dyn Interrupcao>) -> Self {
        Motor { cfg, git, gerador, publicador, fotografo, parar }
    }

    fn repo(&self) -> PathBuf {
        self.cfg.pasta.join("repo")
    }

    fn arvore(&self, item: &Item) -> PathBuf {
        self.cfg.pasta.join("arvores").join(&item.id)
    }

    /// Pega o próximo item da fila, roda e devolve o resultado à fila.
    pub fn rodar_proximo(&self, fila: &dyn Fila) -> Option<(Item, Resultado)> {
        let item = fila.proximo()?;
        let r = self.rodar(&item);
        fila.concluir(&item.id, &r);
        Some((item, r))
    }

    /// Um item, do começo ao PR. Bloqueante: chame de uma thread própria (`spawn_blocking`).
    pub fn rodar(&self, item: &Item) -> Resultado {
        let Some(_vez) = UM_POR_VEZ.try_lock() else {
            return Resultado::Adiado { motivo: "outra automelhoria já está rodando".into() };
        };
        let inicio = Instant::now();
        let arvore = self.arvore(item);
        let r = match self.executar(item, &arvore) {
            Ok(r) => r,
            Err(Pare::Descarta(etapa, motivo)) => Resultado::Descartado { etapa, motivo },
            Err(Pare::Adia(motivo)) => Resultado::Adiado { motivo },
            Err(Pare::Interrompe(motivo)) => Resultado::Interrompido { motivo },
        };
        if arvore.starts_with(&self.cfg.pasta) {
            self.git.remover_arvore(&self.repo(), &arvore, &format!("automelhoria/{}", item.id));
        }
        let _ = std::fs::remove_dir_all(self.cfg.pasta.join("caixa"));
        self.registrar(item, &r, inicio.elapsed());
        r
    }

    fn registrar(&self, item: &Item, r: &Resultado, duracao: Duration) {
        use std::io::Write;
        let etapa = if let Resultado::Descartado { etapa, .. } = r { *etapa } else { "" };
        let linha = json!({
            "quando": chrono::Utc::now().to_rfc3339(),
            "item": item.id,
            "categoria": item.categoria.chave(),
            "resultado": r.estado(),
            "etapa": etapa,
            "motivo": r.motivo(),
            "duracao_s": duracao.as_secs(),
        });
        let _ = std::fs::create_dir_all(&self.cfg.pasta);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.cfg.pasta.join("execucoes.jsonl")) {
            let _ = writeln!(f, "{linha}");
        }
    }

    fn parado(&self) -> R<()> {
        match self.parar.motivo() {
            Some(m) => Err(Pare::Interrompe(m)),
            None => Ok(()),
        }
    }

    fn executar(&self, item: &Item, arvore: &Path) -> R<Resultado> {
        let parar = self.parar.as_ref();
        item.validar().map_err(|e| Pare::Descarta("item", e))?;
        // o texto do item vai para a CLI (nuvem) e para o PR (repositório público)
        for t in [&item.titulo, &item.descricao] {
            if let Err(orion_vault::ScanError::SecretFound(tipo)) = orion_vault::SecretScanner::scan(t) {
                return descarta("item", format!("o item tem um dado sensível ({tipo}); ele não sai do computador"));
            }
        }
        if gerador::precisa_de_prints(item.categoria) && self.fotografo.is_none() {
            return descarta("item", "ainda não há quem tire os prints do front end neste computador");
        }
        self.parado()?;
        let cargo = crate::util::which("cargo").ok_or_else(|| Pare::Adia("cargo não encontrado no PATH".into()))?;

        // limite de PRs abertos e PR repetido
        let abertos = self.publicador.prs_abertos().map_err(Pare::Adia)?;
        let branch = item.branch();
        if abertos.contains(&branch) {
            return descarta("item", "já existe um PR aberto para este item");
        }
        let meus = abertos.iter().filter(|b| b.starts_with("orion/automelhoria/")).count();
        if meus >= self.cfg.max_prs_abertos {
            return Err(Pare::Adia(format!("{meus} PRs de automelhoria já esperam sua revisão")));
        }

        // área isolada
        let infra = de_infra(parar);
        let base = self.git.preparar_clone(&self.repo(), &self.cfg.url_repo, &self.cfg.base, parar).map_err(&infra)?;
        if self.git.existe_no_remoto(&self.repo(), &branch, parar).map_err(&infra)? {
            return descarta("item", "a branch deste item já existe no GitHub");
        }
        let local = format!("automelhoria/{}", item.id);
        self.git.criar_arvore(&self.repo(), arvore, &local, &base, parar).map_err(&infra)?;
        let raiz = arvore.join(regras::RAIZ_CARGO);
        if !raiz.join("Cargo.toml").is_file() {
            return Err(Pare::Adia("o repositório não tem o workspace Orion_Rust".into()));
        }
        let pol = item.categoria.politica();
        let cx = Contexto { motor: self, cargo: &cargo, raiz: &raiz, arvore, item };

        let mut ev = pr::Evidencia::default();
        let (teste_sha, analise_teste) = if pol.prova.em_duas_etapas() {
            let (sha, analise, nomes) = cx.etapa_do_teste(&base, &mut ev)?;
            (Some(sha), Some((analise, nomes)))
        } else {
            (None, None)
        };
        let antes_da_correcao = teste_sha.clone().unwrap_or_else(|| base.clone());

        // a correção
        let nomes: Vec<String> = analise_teste.as_ref().map(|(_, n)| n.iter().map(|(_, nome)| nome.clone()).collect()).unwrap_or_default();
        cx.gerar(Etapa::Correcao, &nomes)?;
        if pol.prova == Prova::Workspace {
            // o Orion atualiza o Cargo.lock só para as versões trocadas (sem compilar nada)
            if !cx.cargo(&["metadata", "--format-version", "1"], false).map_err(&infra)?.ok() {
                return descarta("correção", "as versões pedidas não resolvem no Cargo");
            }
        }
        let final_sha = cx.commit(&item.titulo)?.ok_or_else(|| Pare::Descarta("correção", "o gerador não mudou nada".into()))?;
        let analise = cx.avaliar(Etapa::Correcao, &antes_da_correcao, &final_sha)?;

        // prova da categoria
        let mut crates: BTreeSet<String> = analise.crates.clone();
        if let Some((a, _)) = &analise_teste {
            crates.extend(a.crates.iter().cloned());
        }
        let pacotes = cx.pacotes(&crates)?;
        match pol.prova {
            Prova::TesteNovo | Prova::Medicao => {
                let (_, nomes) = analise_teste.as_ref().expect("etapa do teste");
                if pol.prova == Prova::TesteNovo {
                    cx.passa_depois(nomes, &mut ev)?;
                } else {
                    cx.medir(&antes_da_correcao, &final_sha, nomes, &mut ev)?;
                }
                cx.sem_regressao(&pacotes, &antes_da_correcao, &final_sha, &nomes.iter().map(|(_, n)| n.clone()).collect(), &mut ev)?;
            }
            Prova::Preservacao | Prova::Prints => cx.sem_regressao(&pacotes, &base, &final_sha, &BTreeSet::new(), &mut ev)?,
            Prova::Workspace => cx.sem_regressao(&[], &base, &final_sha, &BTreeSet::new(), &mut ev)?,
        }
        cx.clippy(if pol.prova == Prova::Workspace { &[] } else { &pacotes }, &base, &final_sha, &mut ev)?;
        cx.check_do_ci(&base, &final_sha)?;
        if pol.prova == Prova::Prints {
            cx.prints(&crates, &base, &final_sha, &mut ev)?;
        }

        // nada sensível sai
        let tudo = self.git.diff(arvore, &base, &final_sha, parar).map_err(&infra)?;
        let acrescentado: String = tudo.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).map(|l| &l[1..]).collect::<Vec<_>>().join("\n");
        if let Err(orion_vault::ScanError::SecretFound(tipo)) = orion_vault::SecretScanner::scan(&acrescentado) {
            return descarta("publicação", format!("o diff parece ter um dado sensível ({tipo})"));
        }
        let titulo = pr::titulo(item);
        let corpo = pr::corpo(item, &self.gerador.nome(), std::env::consts::OS, &ev, analise_teste.as_ref().map(|(a, _)| a), &analise, pol.max_linhas);
        if let Err(orion_vault::ScanError::SecretFound(tipo)) = orion_vault::SecretScanner::scan(&format!("{titulo}\n{corpo}")) {
            return descarta("publicação", format!("o texto do PR parece ter um dado sensível ({tipo})"));
        }

        // publicar: o commit exato que foi verificado
        self.parado()?;
        if self.git.sha(arvore, "HEAD", parar).map_err(&infra)? != final_sha {
            cx.ir(&final_sha)?;
        }
        self.git.enviar(&self.repo(), &final_sha, &branch, parar).map_err(&infra)?;
        match self.publicador.abrir(&titulo, &corpo, &branch, &self.cfg.base) {
            Ok((numero, url)) => Ok(Resultado::Aberto { numero, url, branch }),
            Err(e) => {
                // a branch sem PR não fica órfã no GitHub
                let _ = self.git.rede(&self.repo(), &["push", "--no-verify", "origin", "--delete", &branch], &Nunca);
                Err(Pare::Adia(format!("não consegui abrir o PR: {e}")))
            }
        }
    }
}

/// O que as etapas compartilham.
struct Contexto<'a> {
    motor: &'a Motor,
    cargo: &'a Path,
    raiz: &'a Path,
    arvore: &'a Path,
    item: &'a Item,
}

impl Contexto<'_> {
    fn parar(&self) -> &dyn Interrupcao {
        self.motor.parar.as_ref()
    }

    fn infra(&self, e: String) -> Pare {
        match self.parar().motivo() {
            Some(m) => Pare::Interrompe(m),
            None => Pare::Adia(e),
        }
    }

    /// Ambiente dos testes: sem segredos, sem os seus dados e com `HOME` de mentira.
    fn env_cargo(&self) -> HashMap<String, String> {
        let mut e = crate::util::env_limpo();
        let caixa = self.motor.cfg.pasta.join("caixa");
        let home = crate::util::home();
        let cargo_home = std::env::var("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|_| home.join(".cargo"));
        let rustup_home = std::env::var("RUSTUP_HOME").map(PathBuf::from).unwrap_or_else(|_| home.join(".rustup"));
        e.insert("CARGO_HOME".into(), cargo_home.to_string_lossy().into_owned());
        e.insert("RUSTUP_HOME".into(), rustup_home.to_string_lossy().into_owned());
        for (k, sub) in [("HOME", "home"), ("USERPROFILE", "home"), ("APPDATA", "appdata"), ("LOCALAPPDATA", "localappdata"), ("XDG_CONFIG_HOME", "config"), ("XDG_DATA_HOME", "data"), ("XDG_CACHE_HOME", "cache")] {
            let p = caixa.join(sub);
            let _ = std::fs::create_dir_all(&p);
            e.insert(k.into(), p.to_string_lossy().into_owned());
        }
        for (k, sub) in [("ORION_DATA_DIR", "orion-dados"), ("ORION_VAULT_DIR", "orion-vault")] {
            let p = caixa.join(sub);
            let _ = std::fs::create_dir_all(&p);
            e.insert(k.into(), p.to_string_lossy().into_owned());
        }
        e.insert("CARGO_TARGET_DIR".into(), self.motor.cfg.pasta.join("alvo").to_string_lossy().into_owned());
        e.insert("CARGO_TERM_COLOR".into(), "never".into());
        e.insert("CARGO_BUILD_JOBS".into(), self.motor.cfg.jobs.to_string());
        e.insert("CARGO_INCREMENTAL".into(), "0".into());
        e.insert("RUST_BACKTRACE".into(), "0".into());
        e.insert("RUST_TEST_THREADS".into(), self.motor.cfg.jobs.to_string());
        e
    }

    fn cargo(&self, args: &[&str], baixa: bool) -> Result<Saida, String> {
        let p = Pedido {
            exe: self.cargo,
            args: args.iter().map(|s| s.to_string()).collect(),
            cwd: self.raiz,
            env: self.env_cargo(),
            prazo: self.motor.cfg.prazo_cargo,
            limite: 4 * 1024 * 1024,
            baixa_prioridade: baixa,
        };
        let o_que = format!("cargo {}", args.first().unwrap_or(&""));
        processo::rodar(&p, self.parar()).map_err(|f| match f {
            Falha::Interrompido(m) => m,
            outra => outra.texto(&o_que),
        })
    }

    fn cargo_r(&self, args: &[&str]) -> R<Saida> {
        self.cargo(args, true).map_err(|e| self.infra(e))
    }

    fn gerar(&self, etapa: Etapa, testes: &[String]) -> R<()> {
        self.motor.parado()?;
        let instr = gerador::instrucoes(self.item, etapa, testes);
        let nome = if etapa == Etapa::Teste { "teste" } else { "correção" };
        match self.motor.gerador.editar(self.arvore, &instr, self.parar()) {
            Ok(()) => Ok(()),
            Err(ErroGerador::Interrompido(m)) => Err(Pare::Interrompe(m)),
            Err(ErroGerador::Indisponivel(m)) => Err(Pare::Adia(format!("a CLI não está disponível: {m}"))),
            Err(ErroGerador::Falhou(m)) => descarta(nome, format!("o gerador falhou: {m}")),
        }
    }

    fn commit(&self, titulo: &str) -> R<Option<String>> {
        let msg: String = titulo.trim().chars().filter(|c| !c.is_control()).take(72).collect();
        self.motor.git.commit_tudo(self.arvore, &msg, self.parar()).map_err(|e| self.infra(e))
    }

    fn ir(&self, sha: &str) -> R<()> {
        self.motor.git.ir_para(self.arvore, sha, self.parar()).map_err(|e| self.infra(e))
    }

    fn avaliar(&self, etapa: Etapa, de: &str, para: &str) -> R<Analise> {
        let texto = self.motor.git.diff(self.arvore, de, para, self.parar()).map_err(|e| self.infra(e))?;
        let arquivos = diff::analisar(&texto);
        let git = &self.motor.git;
        let antes = |p: &str| git.mostrar(self.arvore, de, p);
        let depois = |p: &str| git.mostrar(self.arvore, para, p);
        let nome = if etapa == Etapa::Teste { "teste" } else { "correção" };
        regras::avaliar(etapa, self.item.categoria, &arquivos, &Lados { antes: &antes, depois: &depois }).map_err(|m| Pare::Descarta(nome, m))
    }

    /// Nome do pacote de cada crate tocado (o `name` do `Cargo.toml`, não a pasta).
    fn pacotes(&self, crates: &BTreeSet<String>) -> R<Vec<String>> {
        let mut v = vec![];
        for c in crates {
            let toml = std::fs::read_to_string(self.raiz.join("crates").join(c).join("Cargo.toml")).map_err(|_| Pare::Descarta("correção", format!("crate {c} sem Cargo.toml")))?;
            let nome = toml
                .split("[package]")
                .nth(1)
                .and_then(|p| p.lines().find_map(|l| l.trim().strip_prefix("name").and_then(|r| r.trim().strip_prefix('=')).map(|n| n.trim().trim_matches('"').to_string())))
                .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .ok_or_else(|| Pare::Descarta("correção", format!("crate {c} sem nome de pacote")))?;
            v.push(nome);
        }
        Ok(v)
    }

    fn alvo(&self, caminho: &str) -> R<Alvo> {
        let c = regras::crate_do_caminho(caminho).ok_or_else(|| Pare::Descarta("teste", format!("{caminho} fora de um crate")))?;
        let pacote = self.pacotes(&[c.clone()].into())?.remove(0);
        let rel = caminho.split_once(&format!("crates/{c}/")).map(|(_, r)| r).unwrap_or("");
        if let Some(t) = rel.strip_prefix("tests/") {
            let Some(stem) = t.strip_suffix(".rs").filter(|s| !s.contains('/')) else {
                return descarta("teste", "teste em subpasta de tests/");
            };
            return Ok(Alvo { pacote, args: vec!["--test".into(), stem.into()], modulo: None });
        }
        let lib = self.raiz.join("crates").join(&c).join("src").join("lib.rs").is_file();
        Ok(Alvo { pacote, args: vec![if lib { "--lib" } else { "--bins" }.into()], modulo: cargo_saida::modulo_do_arquivo(rel) })
    }

    fn args_teste<'b>(alvo: &'b Alvo, extra: &[&'b str]) -> Vec<&'b str> {
        let mut a = vec!["test", "--locked", "-p", alvo.pacote.as_str()];
        a.extend(alvo.args.iter().map(String::as_str));
        a.extend_from_slice(extra);
        a
    }

    /// Etapa 1: só o teste. Devolve o commit, a análise e (alvo, nome completo) de cada teste novo.
    fn etapa_do_teste(&self, base: &str, ev: &mut pr::Evidencia) -> R<(String, Analise, Vec<(Alvo, String)>)> {
        self.gerar(Etapa::Teste, &[])?;
        let sha = self.commit(&format!("Teste: {}", self.item.titulo))?.ok_or_else(|| Pare::Descarta("teste", "o gerador não escreveu o teste".into()))?;
        let analise = self.avaliar(Etapa::Teste, base, &sha)?;
        // nome completo de cada teste novo, pela lista do próprio cargo
        let mut nomes: Vec<(Alvo, String)> = vec![];
        for (caminho, t) in &analise.testes_novos {
            let alvo = self.alvo(caminho)?;
            let s = self.cargo_r(&Self::args_teste(&alvo, &["--", "--list"]))?;
            let lista = cargo_saida::lista(&s.stdout);
            if !s.ok() || lista.is_empty() {
                return descarta("teste", "o teste novo não compila");
            }
            let n = cargo_saida::resolver(std::slice::from_ref(&t.nome), &lista, alvo.modulo.as_deref()).map_err(|e| Pare::Descarta("teste", e))?.remove(0);
            nomes.push((alvo, n));
        }
        ev.testes_novos = nomes.iter().map(|(_, n)| n.clone()).collect();
        if self.item.categoria.politica().prova == Prova::TesteNovo {
            // falha antes, toda vez, compilando
            let rodadas = self.motor.cfg.rodadas_antes;
            for _ in 0..rodadas {
                for (alvo, nome) in &nomes {
                    let s = self.cargo_r(&Self::args_teste(alvo, &["--", "--exact", nome]))?;
                    let r = cargo_saida::rodada(&s.stdout, &s.stderr);
                    if !r.compilou() {
                        return descarta("teste", "o teste novo não compila");
                    }
                    match r.resultados.get(nome) {
                        Some(Estado::Falhou) => {}
                        Some(Estado::Passou) => return descarta("teste", format!("o teste {nome} já passa sem a correção: não prova o problema")),
                        _ => return descarta("teste", format!("o teste {nome} não rodou")),
                    }
                }
            }
            ev.falhas_antes = (rodadas, rodadas);
        }
        Ok((sha, analise, nomes))
    }

    /// Os testes novos passam depois da correção, toda vez.
    fn passa_depois(&self, nomes: &[(Alvo, String)], ev: &mut pr::Evidencia) -> R<()> {
        let rodadas = self.motor.cfg.rodadas_depois;
        for _ in 0..rodadas {
            for (alvo, nome) in nomes {
                let s = self.cargo_r(&Self::args_teste(alvo, &["--", "--exact", nome]))?;
                let r = cargo_saida::rodada(&s.stdout, &s.stderr);
                if !r.compilou() {
                    return descarta("correção", "a correção não compila");
                }
                if r.resultados.get(nome) != Some(&Estado::Passou) {
                    return descarta("correção", format!("o teste {nome} não passou depois da correção"));
                }
            }
        }
        ev.passes_depois = (rodadas, rodadas);
        Ok(())
    }

    fn medidas(&self, alvo: &Alvo, nome: &str) -> R<Vec<u64>> {
        let mut v = vec![];
        for _ in 0..self.motor.cfg.rodadas_medida {
            let mut a = vec!["test", "--locked", "--release", "-p", alvo.pacote.as_str()];
            a.extend(alvo.args.iter().map(String::as_str));
            a.extend(["--", "--exact", nome, "--ignored", "--nocapture", "--test-threads=1"]);
            let s = self.cargo_r(&a)?;
            match (s.ok(), cargo_saida::medida(&s.stdout)) {
                (true, Some(ns)) => v.push(ns),
                (ok, _) => {
                    let ultima: String = s.stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").chars().take(160).collect();
                    let porque = if ok { "não imprimiu ORION_MEDIDA_NS".to_string() } else { format!("não rodou ({ultima})") };
                    return descarta("medição", format!("a medição {porque}"));
                }
            }
        }
        Ok(v)
    }

    /// Performance: a rodada mais lenta de depois ganha da mais rápida de antes, e a mediana cai.
    fn medir(&self, antes: &str, depois: &str, nomes: &[(Alvo, String)], ev: &mut pr::Evidencia) -> R<()> {
        let (alvo, nome) = nomes.first().ok_or_else(|| Pare::Descarta("medição", "sem medição".into()))?;
        self.ir(antes)?;
        let a = self.medidas(alvo, nome)?;
        self.ir(depois)?;
        let d = self.medidas(alvo, nome)?;
        let (ma, md) = (pr::mediana(&a), pr::mediana(&d));
        let mais_lenta_depois = *d.iter().max().unwrap_or(&u64::MAX);
        let mais_rapida_antes = *a.iter().min().unwrap_or(&0);
        let ganho = if ma > 0 { (ma as f64 - md as f64) / ma as f64 } else { 0.0 };
        ev.medidas = Some((a, d));
        if mais_lenta_depois >= mais_rapida_antes || ganho < self.motor.cfg.melhora_minima {
            return descarta("medição", format!("sem ganho claro: mediana de {:.1} ms para {:.1} ms", ma as f64 / 1e6, md as f64 / 1e6));
        }
        Ok(())
    }

    fn suite(&self, pacotes: &[String]) -> R<Rodada> {
        let mut a = vec!["test", "--locked", "--no-fail-fast"];
        if pacotes.is_empty() {
            a.push("--workspace");
        }
        for p in pacotes {
            a.extend(["-p", p.as_str()]);
        }
        let s = self.cargo_r(&a)?;
        Ok(cargo_saida::rodada(&s.stdout, &s.stderr))
    }

    /// A suíte dos crates tocados (vazio: o workspace) antes e depois: nenhuma falha nova, nenhum teste
    /// some, e os `novos` passam a passar. Falha que já existia e continua igual não é culpa da mudança.
    fn sem_regressao(&self, pacotes: &[String], antes: &str, depois: &str, novos: &BTreeSet<String>, ev: &mut pr::Evidencia) -> R<()> {
        self.ir(antes)?;
        let ra = self.suite(pacotes)?;
        if !ra.compilou() {
            return Err(Pare::Adia("a suíte não compila na base".into()));
        }
        self.ir(depois)?;
        let rd = self.suite(pacotes)?;
        if !rd.compilou() {
            return descarta("suíte", "a suíte não compila depois da mudança");
        }
        let preexistentes: BTreeSet<String> = ra.falhas().difference(novos).cloned().collect();
        let novas_falhas: Vec<String> = rd.falhas().difference(&preexistentes).cloned().collect();
        if let Some(t) = novas_falhas.first() {
            return descarta("suíte", format!("{} teste(s) passaram a falhar, como {t}", novas_falhas.len()));
        }
        let sumiram: Vec<&String> = ra.resultados.keys().filter(|n| !rd.resultados.contains_key(*n)).collect();
        if let Some(t) = sumiram.first() {
            return descarta("suíte", format!("o teste {t} sumiu depois da mudança"));
        }
        for n in novos {
            if rd.resultados.get(n) == Some(&Estado::Falhou) {
                return descarta("suíte", format!("o teste {n} falha na suíte inteira"));
            }
        }
        ev.suite = if pacotes.is_empty() { vec!["workspace".into()] } else { pacotes.to_vec() };
        ev.testes_na_suite = rd.resultados.values().filter(|e| **e != Estado::Ignorado).count();
        ev.falhas_preexistentes = preexistentes.into_iter().collect();
        Ok(())
    }

    fn clippy(&self, pacotes: &[String], base: &str, depois: &str, ev: &mut pr::Evidencia) -> R<()> {
        let mut a = vec!["clippy", "--locked", "--all-targets"];
        if pacotes.is_empty() {
            a.push("--workspace");
        }
        for p in pacotes {
            a.extend(["-p", p.as_str()]);
        }
        a.extend(["--", "-D", "warnings"]);
        self.ir(depois)?;
        if self.cargo_r(&a)?.ok() {
            ev.clippy = if pacotes.is_empty() { vec!["workspace".into()] } else { pacotes.to_vec() };
            return Ok(());
        }
        // a base já estava suja? então não é culpa da mudança
        self.ir(base)?;
        let na_base = self.cargo_r(&a)?.ok();
        self.ir(depois)?;
        if na_base {
            descarta("clippy", "o clippy acusou aviso na mudança")
        } else {
            Err(Pare::Adia("o clippy já falha na base".into()))
        }
    }

    /// O mesmo `cargo check` do CI de PR, no workspace inteiro.
    fn check_do_ci(&self, base: &str, depois: &str) -> R<()> {
        let a = ["check", "--locked", "--workspace", "--all-targets"];
        self.ir(depois)?;
        if self.cargo_r(&a)?.ok() {
            return Ok(());
        }
        self.ir(base)?;
        let na_base = self.cargo_r(&a)?.ok();
        self.ir(depois)?;
        if na_base {
            descarta("check", "o workspace não compila com a mudança")
        } else {
            Err(Pare::Adia("o workspace já não compila na base".into()))
        }
    }

    /// Compila `pacotes` na revisão atual e guarda os executáveis em `destino` (o alvo do cargo é um só).
    fn janelas(&self, pacotes: &BTreeSet<String>, destino: &Path) -> R<Option<HashMap<String, PathBuf>>> {
        let mut a = vec!["build", "--locked"];
        for p in pacotes {
            a.extend(["-p", p.as_str(), "--bin", p.as_str()]);
        }
        if !self.cargo_r(&a)?.ok() {
            return Ok(None);
        }
        let pasta = |e: std::io::Error| Pare::Adia(format!("pasta dos prints: {}", e.kind()));
        std::fs::create_dir_all(destino).map_err(pasta)?;
        let mut v = HashMap::new();
        for p in pacotes {
            let nome = format!("{p}{}", std::env::consts::EXE_SUFFIX);
            let exe = destino.join(&nome);
            std::fs::copy(self.motor.cfg.pasta.join("alvo").join("debug").join(&nome), &exe).map_err(pasta)?;
            v.insert(p.clone(), exe);
        }
        Ok(Some(v))
    }

    /// Prints antes e depois das telas em que a mudança aparece, publicados numa branch só de imagens (o diff
    /// do PR fica só com código). Mudança que não aparece em tela nenhuma não está provada: descarta.
    fn prints(&self, crates: &BTreeSet<String>, base: &str, depois: &str, ev: &mut pr::Evidencia) -> R<()> {
        let f = self.motor.fotografo.as_ref().ok_or_else(|| Pare::Descarta("prints", "sem quem tire os prints".into()))?;
        let cenas = f.cenas(crates);
        if cenas.is_empty() {
            return descarta("prints", "nenhuma tela de prévia mostra os crates tocados");
        }
        let pasta = self.motor.cfg.pasta.join("prints").join(&self.item.id);
        let _ = std::fs::remove_dir_all(&pasta);
        let pacotes: BTreeSet<String> = cenas.iter().map(|c| c.pacote.clone()).collect();
        self.ir(base)?;
        let exe_antes = self.janelas(&pacotes, &pasta.join("janelas-antes"))?.ok_or_else(|| Pare::Adia("as janelas não compilam na base".into()))?;
        self.ir(depois)?;
        let exe_depois = self.janelas(&pacotes, &pasta.join("janelas-depois"))?.ok_or_else(|| Pare::Descarta("prints", "as janelas não compilam com a mudança".into()))?;

        let env = self.env_cargo();
        let foto = |exes: &HashMap<String, PathBuf>, c: &fotografo::Cena| f.fotografar(&exes[&c.pacote], c, &env, self.parar());
        let mut mudaram = vec![];
        for c in &cenas {
            // antes, depois e antes de novo: a segunda foto de antes separa a mudança do que se mexe sozinho,
            // e diz se a culpa de uma foto que falhou é da mudança ou do computador
            let antes = foto(&exe_antes, c).map_err(|e| self.infra(format!("não consegui fotografar {}: {e}", c.nome)))?;
            let nova = foto(&exe_depois, c);
            let antes2 = foto(&exe_antes, c).map_err(|e| self.infra(format!("não consegui fotografar {}: {e}", c.nome)))?;
            self.motor.parado()?;
            let nova = nova.map_err(|e| Pare::Descarta("prints", format!("{} não abre com a mudança: {e}", c.nome)))?;
            let n = fotografo::pixels_mudados(&antes, &nova, &antes2);
            if n >= fotografo::MIN_PIXELS {
                mudaram.push((n, c.nome.clone(), antes, nova));
            }
        }
        if mudaram.is_empty() {
            return descarta("prints", format!("a mudança não aparece em nenhuma das {} telas fotografadas", cenas.len()));
        }
        ev.telas = (mudaram.len(), cenas.len());
        mudaram.sort_by_key(|m| std::cmp::Reverse(m.0));
        mudaram.truncate(MAX_PRINTS);
        let (mut antes, mut depois_f) = (vec![], vec![]);
        for (i, (_, _, a, d)) in mudaram.iter().enumerate() {
            for (img, lado, lista) in [(a, "antes", &mut antes), (d, "depois", &mut depois_f)] {
                let p = pasta.join(format!("{lado}-{i}.png"));
                img.save(&p).map_err(|e| Pare::Adia(format!("não consegui gravar o print: {e}")))?;
                lista.push(p);
            }
        }
        let sha = self.publicar_prints(&antes, &depois_f)?;
        let _ = std::fs::remove_dir_all(&pasta);
        let link = |nome: &str| match self.motor.publicador.slug() {
            Some(s) => format!("https://github.com/{s}/blob/{sha}/{nome}?raw=true"),
            None => nome.to_string(),
        };
        for (i, (_, nome, _, _)) in mudaram.iter().enumerate() {
            ev.prints.push(pr::Print { tela: nome.clone(), antes: link(&format!("antes-{i}.png")), depois: link(&format!("depois-{i}.png")) });
        }
        Ok(())
    }

    /// Commit sem pai, só com as imagens, enviado para `orion/automelhoria-prints/<id>`.
    fn publicar_prints(&self, antes: &[PathBuf], depois: &[PathBuf]) -> R<String> {
        let git = &self.motor.git;
        let repo = self.motor.repo();
        let parar = self.parar();
        let indice = self.motor.cfg.pasta.join("prints").join(format!("{}.index", self.item.id));
        let _ = std::fs::remove_file(&indice);
        let mut entradas = vec![];
        for (lado, fotos) in [("antes", antes), ("depois", depois)] {
            for (i, f) in fotos.iter().enumerate() {
                let caminho = f.to_string_lossy().into_owned();
                let blob = git.local(&repo, &["hash-object", "-w", "--no-filters", "--", &caminho], parar).map_err(|e| self.infra(e))?;
                entradas.push((format!("{lado}-{i}.png"), blob.trim().to_string()));
            }
        }
        for (nome, blob) in &entradas {
            let info = format!("100644,{blob},{nome}");
            git.local_com_indice(&repo, &indice, &["update-index", "--add", "--cacheinfo", &info], parar).map_err(|e| self.infra(e))?;
        }
        let arvore = git.local_com_indice(&repo, &indice, &["write-tree"], parar).map_err(|e| self.infra(e))?;
        let (nome, email) = git::AUTOR;
        let commit = git
            .local(&repo, &["-c", &format!("user.name={nome}"), "-c", &format!("user.email={email}"), "commit-tree", arvore.trim(), "-m", &format!("Prints de {}", self.item.id)], parar)
            .map_err(|e| self.infra(e))?;
        let commit = commit.trim().to_string();
        let _ = std::fs::remove_file(&indice);
        let branch = format!("orion/automelhoria-prints/{}", self.item.id.to_lowercase());
        git.enviar(&repo, &commit, &branch, parar).map_err(|e| self.infra(e))?;
        Ok(commit)
    }
}
