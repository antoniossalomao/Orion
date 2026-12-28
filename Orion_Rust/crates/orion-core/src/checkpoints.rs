//! Checkpoints nomeados (F04.14): ponto de restauração tirado antes de uma tarefa do Orion, com o nome
//! do pedido. Cada tarefa de conversa (os turnos de só leitura ficam de fora) arma um ponto quando
//! começa; ele só ganha arquivos na primeira mudança. Enquanto a tarefa roda (inclusive parada numa
//! aprovação), cada arquivo que o Orion cria, sobrescreve ou move pela primeira vez tem o estado de antes
//! guardado na pasta de dados. Restaurar volta tudo o que a tarefa mudou, do fim para o começo.
//!
//! Mesma regra do desfazer (F04.13): só volta o arquivo que ainda está como o Orion deixou. Uma edição
//! sua depois disso (ou de outra tarefa) nunca é sobrescrita; o relatório diz o que ficou e por quê.
//!
//! Tetos: [`MAX_PONTOS`] pontos com arquivos, [`MAX_ARQUIVOS`] arquivos e [`MAX_BYTES`] de cópias por
//! ponto; arquivo anterior acima de [`MAX_COPIA`] não é copiado. Passou do teto, o ponto fica
//! `incompleto` e a restauração avisa que parte da tarefa não tem volta.
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Pontos com arquivos guardados; os mais antigos saem.
pub const MAX_PONTOS: usize = 10;
/// Arquivos com estado anterior guardado num ponto.
pub const MAX_ARQUIVOS: usize = 200;
/// Soma das cópias de um ponto.
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;
/// Maior arquivo anterior que é copiado (o mesmo teto do desfazer).
pub const MAX_COPIA: u64 = crate::desfazer::MAX_COPIA;
/// Tamanho do nome do ponto, tirado do pedido.
pub const MAX_NOME: usize = 80;
/// Mudanças a partir das quais o ponto aparece na lista de atividade: com uma só, o desfazer da escrita já basta.
pub const MIN_MUDANCAS_VISIVEL: u32 = 2;

static PASTA: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Define a pasta dos pontos (`<dados>/checkpoints`). Sem isso, nada é guardado.
pub fn configurar(pasta: PathBuf) {
    *PASTA.lock() = Some(pasta);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Operacao {
    /// Primeira mudança no conteúdo de `path` dentro do ponto; as seguintes só atualizam `sha_depois`.
    Conteudo {
        path: String,
        existia: bool,
        /// SHA-256 do arquivo antes da tarefa (vazio quando não existia).
        sha_antes: String,
        /// Nome da cópia dentro da pasta do ponto; `None` quando não existia ou passou do teto.
        copia: Option<String>,
        /// SHA-256 depois da última escrita do Orion.
        sha_depois: String,
    },
    /// Um lote de movimentos de uma ferramenta (mover para subpastas, renomear em lote).
    Movimentos { pares: Vec<(String, String)> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Ponto {
    pub id: String,
    pub nome: String,
    pub sessao: String,
    /// Segundos desde 1970 (UTC).
    pub criado: i64,
    #[serde(default)]
    pub fechado: Option<i64>,
    #[serde(default)]
    pub restaurado: Option<i64>,
    /// Escritas e lotes de movimento que a tarefa fez, contando repetições no mesmo arquivo.
    #[serde(default)]
    pub mudancas: u32,
    #[serde(default)]
    pub bytes: u64,
    /// Alguma mudança ficou sem estado anterior guardado (teto de arquivos, de bytes ou arquivo grande).
    #[serde(default)]
    pub incompleto: bool,
    #[serde(default)]
    pub operacoes: Vec<Operacao>,
}

impl Ponto {
    pub fn aberto(&self) -> bool {
        self.fechado.is_none()
    }

    /// Caminhos que a tarefa mudou, sem repetir.
    pub fn arquivos(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for op in &self.operacoes {
            match op {
                Operacao::Conteudo { path, .. } => v.push(path.clone()),
                Operacao::Movimentos { pares } => v.extend(pares.iter().map(|(de, _)| de.clone())),
            }
        }
        v.sort();
        v.dedup();
        v
    }
}

/// Estado de um arquivo antes de uma escrita, tirado por [`preparar`].
pub struct Preparo {
    sessao: String,
    alvo: PathBuf,
    existia: bool,
    anterior: Option<Vec<u8>>,
    grande: bool,
}

/// Resultado de [`restaurar`].
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Relatorio {
    pub restaurados: Vec<String>,
    pub apagados: Vec<String>,
    pub ja_estavam: Vec<String>,
    /// `(caminho, motivo)` do que ficou como está.
    pub ficaram: Vec<(String, String)>,
    pub incompleto: bool,
}

impl Relatorio {
    pub fn parcial(&self) -> bool {
        !self.ficaram.is_empty() || self.incompleto
    }

    pub fn resumo(&self, nome: &str) -> String {
        let voltaram = self.restaurados.len() + self.apagados.len();
        let mut s = format!("«{nome}»: {voltaram} arquivo(s) voltaram ao que eram antes da tarefa");
        if !self.apagados.is_empty() {
            s.push_str(&format!(" ({} criado(s) pelo Orion foram apagados)", self.apagados.len()));
        }
        if !self.ficaram.is_empty() {
            let lista: Vec<String> = self.ficaram.iter().take(5).map(|(p, m)| format!("{p}: {m}")).collect();
            s.push_str(&format!(". Ficaram como estão {}: {}", self.ficaram.len(), lista.join("; ")));
        }
        if self.incompleto {
            s.push_str(". Parte da tarefa passou do teto do ponto e não tinha cópia para voltar");
        }
        s
    }
}

fn sha(b: &[u8]) -> String {
    let d = Sha256::digest(b);
    d.iter().map(|x| format!("{x:02x}")).collect()
}

fn indice(pasta: &Path) -> PathBuf {
    pasta.join("indice.json")
}

fn ler(pasta: &Path) -> Vec<Ponto> {
    std::fs::read(indice(pasta)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn gravar(pasta: &Path, l: &[Ponto]) -> std::io::Result<()> {
    std::fs::create_dir_all(pasta)?;
    let tmp = pasta.join("indice.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(l).unwrap_or_default())?;
    std::fs::rename(tmp, indice(pasta))
}

fn agora() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Nome do ponto a partir do pedido: a primeira linha com texto, cortada em [`MAX_NOME`].
pub fn nome_do_pedido(pedido: &str) -> String {
    let linha = pedido.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut n: String = linha.chars().take(MAX_NOME).collect();
    if linha.chars().count() > MAX_NOME {
        n.push('…');
    }
    if n.is_empty() {
        "Tarefa sem nome".into()
    } else {
        n
    }
}

fn sessao_atual() -> Option<String> {
    orion_store::current_scope().session_id.filter(|s| !s.is_empty())
}

/// Fecha o ponto aberto da sessão; ponto sem mudança nenhuma some.
fn fechar_em(pasta: &Path, l: &mut Vec<Ponto>, sessao: &str) {
    let t = agora();
    for p in l.iter_mut().filter(|p| p.sessao == sessao && p.aberto()) {
        p.fechado = Some(t);
    }
    l.retain(|p| {
        let vazio = !p.aberto() && p.operacoes.is_empty() && p.restaurado.is_none();
        if vazio {
            let _ = std::fs::remove_dir_all(pasta.join(&p.id));
        }
        !vazio
    });
}

/// Começa o ponto da tarefa que a sessão vai rodar, com o nome do pedido. `retomada` (`/retomar`, F04.20)
/// continua o ponto aberto da mesma sessão em vez de começar outro. Um ponto que ficou aberto de uma
/// tarefa anterior (queda, aprovação esquecida) é fechado.
pub fn abrir(sessao: &str, pedido: &str, retomada: bool) -> Option<String> {
    let g = PASTA.lock();
    let pasta = g.clone()?;
    let mut l = ler(&pasta);
    if retomada {
        if let Some(p) = l.iter().find(|p| p.sessao == sessao && p.aberto()) {
            return Some(p.id.clone());
        }
    }
    fechar_em(&pasta, &mut l, sessao);
    let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
    l.insert(
        0,
        Ponto { id: id.clone(), nome: nome_do_pedido(pedido), sessao: sessao.into(), criado: agora(), fechado: None, restaurado: None, mudancas: 0, bytes: 0, incompleto: false, operacoes: vec![] },
    );
    podar(&pasta, &mut l);
    gravar(&pasta, &l).ok()?;
    Some(id)
}

/// A tarefa da sessão terminou: o ponto fecha (e fica para restaurar, se mudou alguma coisa).
pub fn fechar(sessao: &str) {
    let g = PASTA.lock();
    let Some(pasta) = g.clone() else { return };
    let mut l = ler(&pasta);
    if !l.iter().any(|p| p.sessao == sessao && p.aberto()) {
        return;
    }
    fechar_em(&pasta, &mut l, sessao);
    let _ = gravar(&pasta, &l);
}

/// Mantém os [`MAX_PONTOS`] pontos mais novos que têm arquivos (os abertos nunca saem).
fn podar(pasta: &Path, l: &mut Vec<Ponto>) {
    let mut com_arquivos = 0;
    l.retain(|p| {
        if p.aberto() || p.operacoes.is_empty() {
            return true;
        }
        com_arquivos += 1;
        let fica = com_arquivos <= MAX_PONTOS;
        if !fica {
            let _ = std::fs::remove_dir_all(pasta.join(&p.id));
        }
        fica
    });
}

/// Tira o estado do arquivo antes de uma escrita da tarefa em curso (a sessão vem do escopo de dados de
/// quem chamou). `None` quando a sessão não tem ponto aberto.
pub fn preparar(alvo: &Path) -> Option<Preparo> {
    let sessao = sessao_atual()?;
    let pasta = PASTA.lock().clone()?;
    let l = ler(&pasta);
    let p = l.iter().find(|p| p.sessao == sessao && p.aberto())?;
    let caminho = alvo.display().to_string();
    // o estado de antes da tarefa já está guardado: nada a copiar
    if p.operacoes.iter().any(|o| matches!(o, Operacao::Conteudo { path, .. } if *path == caminho)) {
        return Some(Preparo { sessao, alvo: alvo.to_path_buf(), existia: true, anterior: None, grande: false });
    }
    let existia = alvo.exists();
    let (anterior, grande) = if existia {
        match std::fs::metadata(alvo) {
            Ok(m) if m.len() > MAX_COPIA => (None, true),
            Ok(_) => match std::fs::read(alvo) {
                Ok(b) => (Some(b), false),
                Err(_) => (None, true),
            },
            Err(_) => (None, true),
        }
    } else {
        (None, false)
    };
    Some(Preparo { sessao, alvo: alvo.to_path_buf(), existia, anterior, grande })
}

/// Registra no ponto a escrita já feita.
pub fn registrar(pr: Preparo) {
    let Ok(depois) = std::fs::read(&pr.alvo) else { return };
    let sha_depois = sha(&depois);
    let g = PASTA.lock();
    let Some(pasta) = g.clone() else { return };
    let mut l = ler(&pasta);
    let Some(p) = l.iter_mut().find(|p| p.sessao == pr.sessao && p.aberto()) else { return };
    let caminho = pr.alvo.display().to_string();
    p.mudancas += 1;
    if let Some(Operacao::Conteudo { sha_depois: s, .. }) = p.operacoes.iter_mut().find(|o| matches!(o, Operacao::Conteudo { path, .. } if *path == caminho)) {
        *s = sha_depois;
    } else {
        let tamanho = pr.anterior.as_ref().map_or(0, |b| b.len() as u64);
        let arquivos = p.operacoes.iter().filter(|o| matches!(o, Operacao::Conteudo { .. })).count();
        let cabe = !pr.grande && arquivos < MAX_ARQUIVOS && p.bytes + tamanho <= MAX_BYTES;
        if !cabe {
            // sem cópia não há como voltar este arquivo: o ponto avisa na restauração
            p.incompleto = true;
        } else {
            let mut copia = None;
            if let Some(b) = &pr.anterior {
                let nome = format!("{}.bak", arquivos);
                let dir = pasta.join(&p.id);
                if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(&nome), b)).is_err() {
                    p.incompleto = true;
                    let _ = gravar(&pasta, &l);
                    return;
                }
                p.bytes += tamanho;
                copia = Some(nome);
            }
            p.operacoes.push(Operacao::Conteudo {
                path: caminho,
                existia: pr.existia,
                sha_antes: pr.anterior.as_deref().map(sha).unwrap_or_default(),
                copia,
                sha_depois,
            });
        }
    }
    podar(&pasta, &mut l);
    let _ = gravar(&pasta, &l);
}

/// Registra um lote de movimentos `(de, para)` já feitos pela tarefa em curso.
pub fn moveu(pares: &[(PathBuf, PathBuf)]) {
    if pares.is_empty() {
        return;
    }
    let Some(sessao) = sessao_atual() else { return };
    let g = PASTA.lock();
    let Some(pasta) = g.clone() else { return };
    let mut l = ler(&pasta);
    let Some(p) = l.iter_mut().find(|p| p.sessao == sessao && p.aberto()) else { return };
    p.mudancas += 1;
    p.operacoes.push(Operacao::Movimentos { pares: pares.iter().map(|(a, b)| (a.display().to_string(), b.display().to_string())).collect() });
    let _ = gravar(&pasta, &l);
}

/// Pontos, do mais novo para o mais antigo.
pub fn listar() -> Vec<Ponto> {
    match PASTA.lock().clone() {
        Some(p) => ler(&p),
        None => vec![],
    }
}

/// Troca o nome de um ponto.
pub fn renomear(id: &str, nome: &str) -> Result<(), String> {
    let nome = nome_do_pedido(nome);
    let g = PASTA.lock();
    let pasta = g.clone().ok_or("os pontos de restauração não estão ligados")?;
    let mut l = ler(&pasta);
    let p = l.iter_mut().find(|p| p.id == id).ok_or("este ponto de restauração não existe mais")?;
    p.nome = nome;
    gravar(&pasta, &l).map_err(|e| e.to_string())
}

/// Apaga um ponto e as cópias dele (os arquivos atuais não mudam).
pub fn apagar(id: &str) -> Result<(), String> {
    let g = PASTA.lock();
    let pasta = g.clone().ok_or("os pontos de restauração não estão ligados")?;
    let mut l = ler(&pasta);
    let antes = l.len();
    l.retain(|p| p.id != id);
    if l.len() == antes {
        return Err("este ponto de restauração não existe mais".into());
    }
    let _ = std::fs::remove_dir_all(pasta.join(id));
    gravar(&pasta, &l).map_err(|e| e.to_string())
}

fn ler_sha(p: &Path) -> Option<String> {
    std::fs::read(p).ok().map(|b| sha(&b))
}

/// Desfaz um lote de movimentos em duas etapas (nome temporário, depois o original), para trocas em
/// cadeia não se atropelarem. Só move de volta o que ainda está onde o Orion pôs e cujo lugar de origem
/// está livre.
fn voltar_movimentos(pares: &[(String, String)], r: &mut Relatorio) {
    let marca = format!(".orion-ckpt-{}-", std::process::id());
    let mut temporarios: Vec<(PathBuf, PathBuf, PathBuf)> = vec![];
    for (i, (de, para)) in pares.iter().enumerate().rev() {
        let (de_p, para_p) = (PathBuf::from(de), PathBuf::from(para));
        if !para_p.is_file() {
            r.ficaram.push((de.clone(), format!("não está mais em {para}")));
            continue;
        }
        let tmp = para_p.with_file_name(format!("{marca}{i}"));
        if std::fs::rename(&para_p, &tmp).is_err() {
            r.ficaram.push((de.clone(), format!("não consegui mexer em {para}")));
            continue;
        }
        temporarios.push((tmp, de_p, para_p));
    }
    for (tmp, de_p, para_p) in temporarios {
        let de = de_p.display().to_string();
        if de_p.exists() {
            let _ = std::fs::rename(&tmp, &para_p);
            r.ficaram.push((de, format!("já existe outro arquivo com esse nome; ficou em {}", para_p.display())));
            continue;
        }
        if let Some(pai) = de_p.parent() {
            let _ = std::fs::create_dir_all(pai);
        }
        match std::fs::rename(&tmp, &de_p) {
            Ok(_) => r.restaurados.push(de),
            Err(_) => {
                let _ = std::fs::rename(&tmp, &para_p);
                r.ficaram.push((de, format!("não consegui mover de volta; ficou em {}", para_p.display())));
            }
        }
    }
}

/// Volta tudo o que a tarefa do ponto `id` mudou, da última mudança para a primeira. Arquivo que mudou
/// depois do Orion (edição sua, outra tarefa) fica como está e entra no relatório.
pub fn restaurar(id: &str) -> Result<(String, Relatorio), String> {
    let g = PASTA.lock();
    let pasta = g.clone().ok_or("os pontos de restauração não estão ligados")?;
    let mut l = ler(&pasta);
    let p = l.iter_mut().find(|p| p.id == id).ok_or("este ponto de restauração não existe mais")?;
    if p.restaurado.is_some() {
        return Err("este ponto já foi restaurado".into());
    }
    let mut r = Relatorio { incompleto: p.incompleto, ..Default::default() };
    for op in p.operacoes.iter().rev() {
        match op {
            Operacao::Movimentos { pares } => voltar_movimentos(pares, &mut r),
            Operacao::Conteudo { path, existia, sha_antes, copia, sha_depois } => {
                let alvo = PathBuf::from(path);
                let atual = if alvo.is_file() { ler_sha(&alvo) } else { None };
                match atual {
                    None if !*existia => r.ja_estavam.push(path.clone()),
                    None => r.ficaram.push((path.clone(), "o arquivo foi movido ou apagado depois".into())),
                    Some(s) if *existia && s == *sha_antes => r.ja_estavam.push(path.clone()),
                    Some(s) if s != *sha_depois => r.ficaram.push((path.clone(), "mudou depois da tarefa; não voltei para não perder essa mudança".into())),
                    Some(_) if !*existia => match std::fs::remove_file(&alvo) {
                        Ok(_) => r.apagados.push(path.clone()),
                        Err(e) => r.ficaram.push((path.clone(), format!("não consegui apagar: {e}"))),
                    },
                    Some(_) => match copia.as_ref().map(|c| std::fs::read(pasta.join(&p.id).join(c))) {
                        Some(Ok(b)) => match std::fs::write(&alvo, b) {
                            Ok(_) => r.restaurados.push(path.clone()),
                            Err(e) => r.ficaram.push((path.clone(), format!("não consegui gravar: {e}"))),
                        },
                        _ => r.ficaram.push((path.clone(), "a cópia de antes da tarefa sumiu".into())),
                    },
                }
            }
        }
    }
    let t = agora();
    p.restaurado = Some(t);
    p.fechado.get_or_insert(t);
    let nome = p.nome.clone();
    let _ = std::fs::remove_dir_all(pasta.join(id));
    gravar(&pasta, &l).map_err(|e| e.to_string())?;
    Ok((r.resumo(&nome), r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use orion_store::{with_scope, DataScope};

    fn na_sessao<T>(s: &str, f: impl FnOnce() -> T) -> T {
        with_scope(DataScope { session_id: Some(s.into()), ..Default::default() }, f)
    }

    fn escrever(alvo: &Path, txt: &str) {
        let pr = preparar(alvo);
        std::fs::write(alvo, txt).unwrap();
        if let Some(pr) = pr {
            registrar(pr);
        }
    }

    // um teste só: a pasta é global ao processo
    #[test]
    fn ponto_guarda_antes_restaura_tudo_e_preserva_edicao_posterior() {
        let d = tempfile::tempdir().unwrap();
        configurar(d.path().join("checkpoints"));
        let (a, b, novo, sub) = (d.path().join("a.txt"), d.path().join("b.txt"), d.path().join("novo.txt"), d.path().join("sub"));
        std::fs::write(&a, "a original").unwrap();
        std::fs::write(&b, "b original").unwrap();
        let m = d.path().join("mover.txt");
        std::fs::write(&m, "mover").unwrap();

        // fora de uma tarefa nada é registrado
        assert!(na_sessao("s1", || preparar(&a)).is_none());

        let id = abrir("s1", "Refatorar o módulo de pagamentos\ncom calma", false).unwrap();
        assert_eq!(listar()[0].nome, "Refatorar o módulo de pagamentos");
        na_sessao("s1", || {
            escrever(&a, "a v1");
            escrever(&a, "a v2");
            escrever(&b, "b v1");
            escrever(&novo, "criado");
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::rename(&m, sub.join("mover.txt")).unwrap();
            moveu(&[(m.clone(), sub.join("mover.txt"))]);
        });
        // outra sessão sem ponto não entra neste
        na_sessao("s2", || escrever(&a, "a v2"));
        fechar("s1");
        let p = listar().into_iter().find(|p| p.id == id).unwrap();
        assert!(!p.aberto());
        assert_eq!(p.mudancas, 5);
        assert_eq!(p.arquivos().len(), 4);

        // você edita b depois da tarefa: b fica
        std::fs::write(&b, "b editado por você").unwrap();
        let (resumo, r) = restaurar(&id).unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "a original");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b editado por você");
        assert!(!novo.exists());
        assert_eq!(std::fs::read_to_string(&m).unwrap(), "mover");
        assert!(!sub.join("mover.txt").exists());
        assert_eq!(r.apagados, [novo.display().to_string()]);
        assert_eq!(r.ficaram.len(), 1);
        assert!(r.parcial());
        assert!(resumo.contains("Ficaram como estão 1"), "{resumo}");
        assert!(restaurar(&id).is_err(), "não restaura duas vezes");

        // tarefa que não muda nada não deixa ponto
        let vazio = abrir("s1", "só uma pergunta", false).unwrap();
        fechar("s1");
        assert!(listar().iter().all(|p| p.id != vazio));

        // retomada continua o ponto aberto; tarefa nova fecha o anterior
        let t1 = abrir("s3", "tarefa longa", false).unwrap();
        assert_eq!(abrir("s3", "/retomar", true).unwrap(), t1);
        na_sessao("s3", || escrever(&a, "a t1"));
        let t2 = abrir("s3", "outra", false).unwrap();
        assert_ne!(t1, t2);
        assert!(!listar().iter().find(|p| p.id == t1).unwrap().aberto());

        // troca em cadeia (x↔y) volta certa
        let (x, y) = (d.path().join("x"), d.path().join("y"));
        std::fs::write(&x, "X").unwrap();
        std::fs::write(&y, "Y").unwrap();
        let t3 = abrir("s4", "trocar nomes", false).unwrap();
        let tmp = d.path().join("t");
        std::fs::rename(&x, &tmp).unwrap();
        std::fs::rename(&y, &x).unwrap();
        std::fs::rename(&tmp, &y).unwrap();
        na_sessao("s4", || moveu(&[(x.clone(), y.clone()), (y.clone(), x.clone())]));
        fechar("s4");
        restaurar(&t3).unwrap();
        assert_eq!(std::fs::read_to_string(&x).unwrap(), "X");
        assert_eq!(std::fs::read_to_string(&y).unwrap(), "Y");

        renomear(&t2, "novo nome").unwrap();
        assert_eq!(listar().iter().find(|p| p.id == t2).unwrap().nome, "novo nome");
        apagar(&t2).unwrap();
        assert!(listar().iter().all(|p| p.id != t2));
    }
}
