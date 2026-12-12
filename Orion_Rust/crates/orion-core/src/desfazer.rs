//! Recibo de ação com desfazer (F04.13): antes de o Orion criar ou sobrescrever um arquivo pela
//! ferramenta `escrever_arquivo`, o estado anterior fica guardado na pasta de dados. Você desfaz pela
//! tela Aprovações (histórico de atividade). Só volta se o arquivo ainda está como o Orion deixou:
//! uma edição sua depois disso nunca é sobrescrita pelo desfazer.
//!
//! Guarda as últimas [`MAX_ENTRADAS`] escritas; arquivo anterior acima de [`MAX_COPIA`] não é copiado
//! e a escrita fica sem desfazer (o recibo diz isso).
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Quantas escritas ficam no histórico de desfazer.
pub const MAX_ENTRADAS: usize = 50;
/// Maior arquivo anterior que é copiado para poder voltar (o mesmo teto da escrita).
pub const MAX_COPIA: u64 = crate::tools::fs_tools::MAX_ESCRITA as u64;

static PASTA: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Define a pasta do histórico (`<dados>/desfazer`). Sem isso, nada é guardado.
pub fn configurar(pasta: PathBuf) {
    *PASTA.lock() = Some(pasta);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entrada {
    pub id: String,
    /// Segundos desde 1970 (UTC).
    pub ts: i64,
    pub path: String,
    /// `criou`, `sobrescreveu` ou `acrescentou`.
    pub acao: String,
    /// SHA-256 do arquivo logo depois da escrita do Orion.
    pub sha_depois: String,
    /// `true` quando havia arquivo antes e a cópia dele está em `<id>.bak`.
    pub tem_copia: bool,
    #[serde(default)]
    pub desfeito: bool,
}

/// Estado do arquivo antes da escrita, tirado por [`preparar`].
pub struct Preparo {
    pasta: PathBuf,
    alvo: PathBuf,
    anterior: Option<Vec<u8>>,
    existia: bool,
}

fn sha(b: &[u8]) -> String {
    let d = Sha256::digest(b);
    d.iter().map(|x| format!("{x:02x}")).collect()
}

fn indice(pasta: &Path) -> PathBuf {
    pasta.join("indice.json")
}

fn ler(pasta: &Path) -> Vec<Entrada> {
    std::fs::read(indice(pasta)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn gravar(pasta: &Path, l: &[Entrada]) -> std::io::Result<()> {
    std::fs::create_dir_all(pasta)?;
    let tmp = pasta.join("indice.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(l).unwrap_or_default())?;
    std::fs::rename(tmp, indice(pasta))
}

/// Tira o retrato do arquivo antes de escrever. `None` quando o histórico não está ligado ou o arquivo
/// anterior passa do teto (a escrita segue, só sem desfazer).
pub fn preparar(alvo: &Path) -> Option<Preparo> {
    let pasta = PASTA.lock().clone()?;
    let existia = alvo.exists();
    let anterior = if existia {
        if std::fs::metadata(alvo).ok()?.len() > MAX_COPIA {
            return None;
        }
        Some(std::fs::read(alvo).ok()?)
    } else {
        None
    };
    Some(Preparo { pasta, alvo: alvo.to_path_buf(), anterior, existia })
}

/// Registra a escrita já feita e devolve o id do recibo.
pub fn registrar(p: Preparo, acrescentou: bool) -> Option<String> {
    let depois = std::fs::read(&p.alvo).ok()?;
    let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
    std::fs::create_dir_all(&p.pasta).ok()?;
    if let Some(b) = &p.anterior {
        std::fs::write(p.pasta.join(format!("{id}.bak")), b).ok()?;
    }
    let _g = PASTA.lock();
    let mut l = ler(&p.pasta);
    l.insert(
        0,
        Entrada {
            id: id.clone(),
            ts: chrono::Utc::now().timestamp(),
            path: p.alvo.display().to_string(),
            acao: if !p.existia { "criou" } else if acrescentou { "acrescentou" } else { "sobrescreveu" }.into(),
            sha_depois: sha(&depois),
            tem_copia: p.anterior.is_some(),
            desfeito: false,
        },
    );
    for velha in l.iter().skip(MAX_ENTRADAS) {
        let _ = std::fs::remove_file(p.pasta.join(format!("{}.bak", velha.id)));
    }
    l.truncate(MAX_ENTRADAS);
    gravar(&p.pasta, &l).ok()?;
    Some(id)
}

/// Histórico, do mais novo para o mais antigo.
pub fn listar() -> Vec<Entrada> {
    match PASTA.lock().clone() {
        Some(p) => ler(&p),
        None => vec![],
    }
}

/// Volta o arquivo ao estado de antes da escrita `id`: recoloca o conteúdo anterior ou apaga o arquivo
/// que o Orion criou. Recusa se o arquivo mudou depois (edição sua ou outra escrita) ou se já foi desfeito.
pub fn desfazer(id: &str) -> Result<String, String> {
    let g = PASTA.lock();
    let pasta = g.clone().ok_or("o histórico de desfazer não está ligado")?;
    let mut l = ler(&pasta);
    let e = l.iter_mut().find(|e| e.id == id).ok_or("esta ação não está mais no histórico de desfazer")?;
    if e.desfeito {
        return Err("esta ação já foi desfeita".into());
    }
    let alvo = PathBuf::from(&e.path);
    let atual = std::fs::read(&alvo).map_err(|_| format!("não consegui ler {}: o arquivo foi movido ou apagado", e.path))?;
    if sha(&atual) != e.sha_depois {
        return Err(format!("{} mudou depois da escrita do Orion; não desfiz para não perder essa mudança", e.path));
    }
    let msg = if e.tem_copia {
        let copia = std::fs::read(pasta.join(format!("{id}.bak"))).map_err(|_| "a cópia do arquivo anterior sumiu".to_string())?;
        std::fs::write(&alvo, copia).map_err(|err| format!("não consegui restaurar {}: {err}", e.path))?;
        format!("{} voltou ao que era antes", e.path)
    } else {
        std::fs::remove_file(&alvo).map_err(|err| format!("não consegui apagar {}: {err}", e.path))?;
        format!("{} foi apagado (o Orion tinha criado)", e.path)
    };
    e.desfeito = true;
    let _ = std::fs::remove_file(pasta.join(format!("{id}.bak")));
    gravar(&pasta, &l).map_err(|err| err.to_string())?;
    Ok(msg)
}

/// Prévia de uma escrita pendente de `escrever_arquivo` (F11.02): diff do arquivo atual para o que
/// ficaria, com 3 linhas de contexto, cada linha começando por `+`, `-` ou espaço. Até `max` linhas.
pub fn previa(path: &str, conteudo: &str, acrescentar: bool, max: usize) -> Vec<String> {
    let alvo = crate::util::expanduser(path);
    let antes = match std::fs::metadata(&alvo) {
        Ok(m) if m.len() <= MAX_COPIA => std::fs::read_to_string(&alvo).unwrap_or_default(),
        Ok(_) => return vec![" (arquivo grande demais para mostrar o diff)".into()],
        Err(_) => String::new(),
    };
    let depois = if acrescentar { format!("{antes}{conteudo}") } else { conteudo.to_string() };
    let d = similar::TextDiff::from_lines(&antes, &depois);
    let mut l = vec![];
    for (i, grupo) in d.grouped_ops(3).iter().enumerate() {
        if i > 0 {
            l.push(" …".to_string());
        }
        for op in grupo {
            for c in d.iter_changes(op) {
                let sinal = match c.tag() {
                    similar::ChangeTag::Insert => '+',
                    similar::ChangeTag::Delete => '-',
                    similar::ChangeTag::Equal => ' ',
                };
                l.push(format!("{sinal}{}", c.value().trim_end_matches(['\r', '\n'])));
                if l.len() >= max {
                    l.push(" … (diff cortado)".into());
                    return l;
                }
            }
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    // um teste só: a pasta é global ao processo
    #[test]
    fn desfaz_sobrescrita_criacao_e_recusa_edicao_posterior() {
        let d = tempfile::tempdir().unwrap();
        configurar(d.path().join("desfazer"));
        let f = d.path().join("a.txt");
        std::fs::write(&f, "antes").unwrap();

        let p = preparar(&f).unwrap();
        std::fs::write(&f, "depois").unwrap();
        let id = registrar(p, false).unwrap();
        assert_eq!(listar()[0].acao, "sobrescreveu");
        desfazer(&id).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "antes");
        assert!(desfazer(&id).is_err(), "não desfaz duas vezes");

        let novo = d.path().join("novo.txt");
        let p = preparar(&novo).unwrap();
        std::fs::write(&novo, "x").unwrap();
        let id = registrar(p, false).unwrap();
        desfazer(&id).unwrap();
        assert!(!novo.exists());

        let p = preparar(&f).unwrap();
        std::fs::write(&f, "do orion").unwrap();
        let id = registrar(p, false).unwrap();
        std::fs::write(&f, "editado por você").unwrap();
        assert!(desfazer(&id).is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "editado por você");

        std::fs::write(&f, "a\nb\nc\n").unwrap();
        let p = previa(f.to_str().unwrap(), "a\nB\nc\n", false, 100);
        assert_eq!(p, [" a", "-b", "+B", " c"]);
        assert_eq!(previa(d.path().join("nada.txt").to_str().unwrap(), "x\n", false, 100), ["+x"]);
    }
}
