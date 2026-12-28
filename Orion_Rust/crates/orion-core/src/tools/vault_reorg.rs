//! F06.25: reorganizar o vault só com proposta e aprovação.
//!
//! Duas ferramentas. `propor_reorganizacao_vault` só confere o plano (origem → destino, tamanho) e não mexe
//! em nada. `reorganizar_vault` move os arquivos e pede aprovação a cada execução, mesmo com a autorização
//! persistente ligada: o cartão do chat mostra o plano inteiro, linha por linha (proposta D08 da #112:
//! planos de arquivos sem tela própria, só cartão de aprovação no chat).
//!
//! Limites que a ferramenta impõe a si mesma (REGRAS.md: o vault é sincronizado pelo Orion, sem
//! sobrescrever nada):
//! - só move: o nome do arquivo não muda, então os `[[links]]` do Obsidian continuam achando a nota;
//! - nunca sobrescreve, nunca apaga, nunca segue atalho e nunca sai do vault;
//! - pastas ocultas (`.obsidian`, `.git`, `.trash`) e pastas bloqueadas ficam de fora;
//! - se um passo falha, o que já foi movido volta para o lugar.

use super::registry::{obj, Args, Tool};
use orion_policy::{Risk, ToolSpec};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

pub const PROPOR: &str = "propor_reorganizacao_vault";
pub const NOME: &str = "reorganizar_vault";
/// Itens por plano: o cartão precisa caber inteiro na tela de aprovação.
pub const MAX_MOVIMENTOS: usize = 40;
const MAX_CAMINHO: usize = 400;

/// Classes das duas ferramentas: propor é leitura; reorganizar é escrita que pede aprovação sempre.
pub fn specs() -> Vec<(ToolSpec, (u32, u64))> {
    vec![
        (ToolSpec::new(PROPOR, Risk::Read), (20, 300)),
        (ToolSpec { require_confirmation: true, always_confirm: true, ..ToolSpec::new(NOME, Risk::Write) }, (3, 300)),
    ]
}

/// Um item do plano já conferido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movimento {
    pub de: String,
    pub para: String,
    pub bytes: u64,
}

/// Plano conferido contra o disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plano {
    pub itens: Vec<Movimento>,
}

impl Plano {
    pub fn total(&self) -> u64 {
        self.itens.iter().map(|m| m.bytes).sum()
    }

    /// Linhas do cartão: `origem → destino  (tamanho)`.
    pub fn linhas(&self) -> Vec<String> {
        self.itens.iter().map(|m| format!("{} → {}  ({})", m.de, m.para, tamanho(m.bytes))).collect()
    }

    pub fn resumo(&self) -> String {
        let n = self.itens.len();
        format!("{n} {} · {}", if n == 1 { "arquivo" } else { "arquivos" }, tamanho(self.total()))
    }

    fn json(&self) -> Value {
        json!({
            "itens": self.itens.iter().map(|m| json!({"de": m.de, "para": m.para, "bytes": m.bytes, "tamanho": tamanho(m.bytes)})).collect::<Vec<_>>(),
            "resumo": self.resumo(),
        })
    }
}

/// Tamanho legível (B, KB, MB), em pt-BR.
pub fn tamanho(bytes: u64) -> String {
    match bytes {
        b if b < 1024 => format!("{b} B"),
        b if b < 1024 * 1024 => format!("{:.1} KB", b as f64 / 1024.0).replace('.', ","),
        b => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)).replace('.', ","),
    }
}

/// Caminho relativo ao vault, sem `..`, sem `.`, sem parte oculta e sem ser absoluto. Barras `\` viram `/`.
fn relativo(texto: &str) -> Result<String, String> {
    let t = texto.trim().replace('\\', "/");
    if t.starts_with('/') || t.contains(':') {
        return Err(format!("use caminhos relativos ao vault: {texto}"));
    }
    let t = t.trim_end_matches('/').to_string();
    if t.is_empty() || t.chars().count() > MAX_CAMINHO || t.chars().any(char::is_control) {
        return Err(format!("caminho inválido: {texto:?}"));
    }
    let p = Path::new(&t);
    for c in p.components() {
        match c {
            Component::Normal(n) if !n.to_string_lossy().starts_with('.') => {}
            Component::Normal(_) => return Err(format!("pastas e arquivos ocultos (.obsidian, .git, .trash) ficam de fora: {t}")),
            _ => return Err(format!("caminho inválido: {t}")),
        }
    }
    Ok(t)
}

/// Nenhuma parte do caminho dentro do vault é atalho, e o que existe continua dentro do vault.
fn dentro_sem_atalho(vault: &Path, rel: &str) -> Result<(), String> {
    let mut atual = vault.to_path_buf();
    for parte in Path::new(rel).components() {
        atual.push(parte);
        match std::fs::symlink_metadata(&atual) {
            Ok(m) if m.file_type().is_symlink() => return Err(format!("atalho no caminho: {rel}")),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let mut existente = vault.join(rel);
    while !existente.exists() {
        if !existente.pop() {
            break;
        }
    }
    if !existente.canonicalize().is_ok_and(|c| c.starts_with(vault)) {
        return Err(format!("fora do vault: {rel}"));
    }
    Ok(())
}

fn bloqueada(alvo: &Path, bloqueadas: &[PathBuf]) -> bool {
    let a = orion_policy::paths::norm(&alvo.to_string_lossy());
    bloqueadas.iter().any(|b| {
        let b = orion_policy::paths::norm(&b.to_string_lossy());
        let b = b.trim_end_matches(['/', '\\']);
        a == b || a.starts_with(&format!("{b}/")) || a.starts_with(&format!("{b}\\"))
    })
}

/// Confere o plano inteiro contra o disco, sem mexer em nada. Qualquer item ruim recusa o plano todo:
/// o que você aprova é exatamente o que roda.
pub fn conferir(vault: &Path, bloqueadas: &[PathBuf], movimentos: &Value) -> Result<Plano, String> {
    let vault = vault.canonicalize().map_err(|_| "o vault configurado não existe neste computador".to_string())?;
    if bloqueada(&vault, bloqueadas) {
        return Err("o vault está numa pasta bloqueada".into());
    }
    let lista = movimentos.as_array().ok_or("movimentos precisa ser uma lista de {de, para}")?;
    if lista.is_empty() {
        return Err("o plano está vazio".into());
    }
    if lista.len() > MAX_MOVIMENTOS {
        return Err(format!("o plano tem {} itens; divida em partes de até {MAX_MOVIMENTOS}", lista.len()));
    }
    let (mut origens, mut destinos) = (HashSet::new(), HashSet::new());
    let mut itens = vec![];
    for m in lista {
        let de = relativo(m["de"].as_str().ok_or("cada item precisa de 'de' e 'para'")?)?;
        let para = relativo(m["para"].as_str().ok_or("cada item precisa de 'de' e 'para'")?)?;
        if de == para {
            return Err(format!("origem e destino iguais: {de}"));
        }
        if Path::new(&de).file_name() != Path::new(&para).file_name() {
            return Err(format!("só mover, sem renomear (o nome muda os links): {de} → {para}"));
        }
        let chave = |s: &str| if cfg!(windows) || cfg!(target_os = "macos") { s.to_lowercase() } else { s.to_string() };
        if !origens.insert(chave(&de)) || !destinos.insert(chave(&para)) {
            return Err(format!("o mesmo arquivo aparece duas vezes no plano: {de} → {para}"));
        }
        dentro_sem_atalho(&vault, &de)?;
        dentro_sem_atalho(&vault, &para)?;
        let (origem, destino) = (vault.join(&de), vault.join(&para));
        if bloqueada(&origem, bloqueadas) || bloqueada(&destino, bloqueadas) {
            return Err(format!("pasta bloqueada no caminho: {de} → {para}"));
        }
        let meta = std::fs::symlink_metadata(&origem).map_err(|_| format!("não existe no vault: {de}"))?;
        if !meta.is_file() {
            return Err(format!("só arquivos, não pastas: {de}"));
        }
        if std::fs::symlink_metadata(&destino).is_ok() {
            return Err(format!("já existe um arquivo em {para}; nada é sobrescrito"));
        }
        itens.push(Movimento { de, para, bytes: meta.len() });
    }
    // um destino que é origem de outro item dependeria da ordem: fora
    for m in &itens {
        let chave = if cfg!(windows) || cfg!(target_os = "macos") { m.para.to_lowercase() } else { m.para.clone() };
        if origens.contains(&chave) {
            return Err(format!("o destino {} é a origem de outro item; faça em dois planos", m.para));
        }
    }
    Ok(Plano { itens })
}

/// Confere de novo e move. Se um passo falha, desfaz os anteriores na ordem inversa.
pub fn aplicar(vault: &Path, bloqueadas: &[PathBuf], movimentos: &Value) -> Result<Plano, String> {
    let plano = conferir(vault, bloqueadas, movimentos)?;
    let vault = vault.canonicalize().map_err(|e| e.to_string())?;
    let mut feitos: Vec<(PathBuf, PathBuf, Vec<PathBuf>)> = vec![];
    for m in &plano.itens {
        let (origem, destino) = (vault.join(&m.de), vault.join(&m.para));
        let pai = destino.parent().unwrap_or(&vault).to_path_buf();
        let mut criadas = vec![];
        let mut p = pai.clone();
        while !p.exists() && p.starts_with(&vault) {
            criadas.push(p.clone());
            if !p.pop() {
                break;
            }
        }
        let passo = std::fs::create_dir_all(&pai).and_then(|_| {
            // conferido logo antes: nada surgiu no destino desde a aprovação
            if std::fs::symlink_metadata(&destino).is_ok() {
                return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "destino ocupado"));
            }
            std::fs::rename(&origem, &destino)
        });
        if let Err(e) = passo {
            for c in criadas.iter() {
                let _ = std::fs::remove_dir(c);
            }
            for (o, d, pastas) in feitos.iter().rev() {
                let _ = std::fs::rename(d, o);
                for c in pastas {
                    let _ = std::fs::remove_dir(c);
                }
            }
            return Err(format!("não foi possível mover {} ({e}); nada ficou mudado", m.de));
        }
        feitos.push((origem, destino, criadas));
    }
    Ok(plano)
}

fn sem_vault() -> Value {
    json!({"erro": "nenhum vault configurado: escolha a pasta em Configurações › Memória"})
}

const ESQUEMA_ITEM: &str = "Lista de {de, para} com caminhos relativos ao vault, usando /. Só mover: o nome do arquivo não muda.";

/// Vault e pastas bloqueadas das ferramentas registradas, para o cartão de aprovação ler os tamanhos.
static CONFIG: std::sync::RwLock<Option<(Option<PathBuf>, Vec<PathBuf>)>> = std::sync::RwLock::new(None);

/// As duas ferramentas. `vault` é o configurado (ou detectado); `bloqueadas`, as pastas bloqueadas.
pub fn ferramentas(vault: Option<PathBuf>, bloqueadas: Vec<PathBuf>) -> Vec<Tool> {
    if let Ok(mut c) = CONFIG.write() {
        *c = Some((vault.clone(), bloqueadas.clone()));
    }
    let esquema = obj(
        json!({"movimentos": {"type": "array", "maxItems": MAX_MOVIMENTOS, "description": ESQUEMA_ITEM, "items": {"type": "object", "properties": {"de": {"type": "string"}, "para": {"type": "string"}}, "required": ["de", "para"], "additionalProperties": false}}}),
        &["movimentos"],
    );
    let (v1, b1) = (vault.clone(), bloqueadas.clone());
    vec![
        Tool::sync(
            PROPOR,
            "Confere uma proposta de reorganização do vault (mover notas e anexos entre pastas) sem mexer em nada e devolve o plano com o tamanho de cada item. Mostre o plano ao Antônio e só chame reorganizar_vault com o mesmo plano se ele quiser.",
            esquema.clone(),
            move |a: Args| {
                let Some(v) = v1.as_deref() else { return Ok(sem_vault()) };
                Ok(match conferir(v, &b1, a.get("movimentos").unwrap_or(&Value::Null)) {
                    Ok(p) => {
                        let mut r = p.json();
                        r["ok"] = json!(true);
                        r["proximo_passo"] = json!("Nada foi movido. Para aplicar, chame reorganizar_vault com estes mesmos movimentos: o Antônio aprova no cartão.");
                        r
                    }
                    Err(e) => json!({"erro": e}),
                })
            },
        ),
        Tool::sync(
            NOME,
            "Move notas e anexos dentro do vault conforme o plano aprovado pelo Antônio no cartão do chat. Só move (o nome não muda), nunca sobrescreve nem apaga, e desfaz tudo se um passo falhar. Proponha antes com propor_reorganizacao_vault.",
            esquema,
            move |a: Args| {
                let Some(v) = vault.as_deref() else { return Ok(sem_vault()) };
                Ok(match aplicar(v, &bloqueadas, a.get("movimentos").unwrap_or(&Value::Null)) {
                    Ok(p) => {
                        let mut r = p.json();
                        r["ok"] = json!(true);
                        r["movidos"] = json!(p.itens.len());
                        r["aviso"] = json!("A sincronização do vault leva a mudança ao GitHub na próxima rodada.");
                        r
                    }
                    Err(e) => json!({"erro": e}),
                })
            },
        ),
    ]
}

/// Cartão do plano para a aprovação de `tool`, com o vault das ferramentas registradas. `None` para
/// qualquer outra ferramenta.
pub fn cartao_da_aprovacao(tool: &str, args: &Value) -> Option<Value> {
    if tool != NOME {
        return None;
    }
    let c = CONFIG.read().ok().and_then(|c| c.clone());
    let (vault, bloqueadas) = c.unwrap_or_default();
    Some(cartao(vault.as_deref(), &bloqueadas, args))
}

/// Cartão do chat para `reorganizar_vault`: o plano inteiro como linhas, com o tamanho de cada item lido
/// do disco agora. Se o plano não passa na conferência, o cartão mostra o motivo (dá para negar).
pub fn cartao(vault: Option<&Path>, bloqueadas: &[PathBuf], args: &Value) -> Value {
    let movimentos = args.get("movimentos").unwrap_or(&Value::Null);
    match vault.map(|v| conferir(v, bloqueadas, movimentos)) {
        Some(Ok(p)) => json!({"lines": p.linhas(), "summary": p.resumo(), "ok": true}),
        Some(Err(e)) => json!({"lines": [format!("Plano recusado: {e}")], "summary": "plano inválido", "ok": false}),
        None => json!({"lines": ["Nenhum vault configurado"], "summary": "sem vault", "ok": false}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("00 Inbox")).unwrap();
        std::fs::create_dir_all(d.path().join(".obsidian")).unwrap();
        std::fs::write(d.path().join("00 Inbox/Ideia.md"), "# Ideia\n[[Outra]]").unwrap();
        std::fs::write(d.path().join("00 Inbox/foto.png"), vec![0u8; 2048]).unwrap();
        std::fs::write(d.path().join("Outra.md"), "# Outra").unwrap();
        d
    }

    #[test]
    fn propor_nao_mexe_e_mostra_tamanho() {
        let d = vault();
        let p = conferir(d.path(), &[], &json!([{"de": "00 Inbox/Ideia.md", "para": "01 Projetos/Ideia.md"}, {"de": "00 Inbox\\foto.png", "para": "Anexos/foto.png"}])).unwrap();
        assert_eq!(p.itens.len(), 2);
        assert_eq!(p.itens[1].de, "00 Inbox/foto.png");
        assert_eq!(p.linhas()[1], "00 Inbox/foto.png → Anexos/foto.png  (2,0 KB)");
        assert!(d.path().join("00 Inbox/Ideia.md").is_file());
        assert!(!d.path().join("01 Projetos").exists());
    }

    #[test]
    fn recusa_renomear_sobrescrever_sair_e_oculto() {
        let d = vault();
        let r = |m: Value| conferir(d.path(), &[], &m).unwrap_err();
        assert!(r(json!([{"de": "00 Inbox/Ideia.md", "para": "Ideia nova.md"}])).contains("renomear"));
        assert!(r(json!([{"de": "00 Inbox/Ideia.md", "para": "00 Inbox/../Ideia.md"}])).contains("inválido"));
        assert!(r(json!([{"de": "Outra.md", "para": ".obsidian/Outra.md"}])).contains("ocultos"));
        assert!(r(json!([{"de": "/etc/passwd", "para": "x/passwd"}])).contains("relativos"));
        assert!(r(json!([{"de": "C:\\Windows\\win.ini", "para": "x/win.ini"}])).contains("relativos"));
        std::fs::create_dir_all(d.path().join("Arquivo")).unwrap();
        std::fs::write(d.path().join("Arquivo/Outra.md"), "x").unwrap();
        assert!(r(json!([{"de": "Outra.md", "para": "Arquivo/Outra.md"}])).contains("sobrescrito"));
        assert!(r(json!([{"de": "Nada.md", "para": "X/Nada.md"}])).contains("não existe"));
        assert!(r(json!([])).contains("vazio"));
        let muitos: Vec<Value> = (0..=MAX_MOVIMENTOS).map(|i| json!({"de": format!("a{i}.md"), "para": format!("b/a{i}.md")})).collect();
        assert!(r(Value::Array(muitos)).contains("divida"));
    }

    #[test]
    fn respeita_pasta_bloqueada() {
        let d = vault();
        let bloqueadas = vec![d.path().canonicalize().unwrap().join("Privado")];
        let e = conferir(d.path(), &bloqueadas, &json!([{"de": "Outra.md", "para": "Privado/Outra.md"}])).unwrap_err();
        assert!(e.contains("bloqueada"));
    }

    #[test]
    fn aplicar_move_e_desfaz_se_falhar() {
        let d = vault();
        let plano = json!([{"de": "00 Inbox/Ideia.md", "para": "01 Projetos/Ideia.md"}, {"de": "Outra.md", "para": "Notas/Outra.md"}]);
        aplicar(d.path(), &[], &plano).unwrap();
        assert!(d.path().join("01 Projetos/Ideia.md").is_file());
        assert!(d.path().join("Notas/Outra.md").is_file());
        assert!(!d.path().join("Outra.md").exists());
        // o segundo destino passa a existir entre a conferência e o movimento: nada fica pela metade
        let d = vault();
        std::fs::create_dir_all(d.path().join("Notas")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(d.path().join("Notas"), std::fs::Permissions::from_mode(0o500)).unwrap();
            if std::fs::write(d.path().join("Notas/teste"), "x").is_err() {
                let e = aplicar(d.path(), &[], &plano).unwrap_err();
                assert!(e.contains("nada ficou mudado"));
                assert!(d.path().join("00 Inbox/Ideia.md").is_file(), "o primeiro item voltou para o lugar");
                assert!(!d.path().join("01 Projetos").exists(), "a pasta criada para ele saiu");
            }
            std::fs::set_permissions(d.path().join("Notas"), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    #[test]
    fn cartao_mostra_o_plano_inteiro_ou_o_motivo() {
        let d = vault();
        let c = cartao(Some(d.path()), &[], &json!({"movimentos": [{"de": "Outra.md", "para": "Notas/Outra.md"}]}));
        assert_eq!(c["lines"][0], "Outra.md → Notas/Outra.md  (7 B)");
        assert_eq!(c["summary"], "1 arquivo · 7 B");
        let c = cartao(Some(d.path()), &[], &json!({"movimentos": [{"de": "Outra.md", "para": "Outro.md"}]}));
        assert_eq!(c["ok"], false);
        assert!(c["lines"][0].as_str().unwrap().starts_with("Plano recusado"));
    }

    #[test]
    fn reorganizar_pede_aprovacao_sempre() {
        let (spec, _) = specs().into_iter().find(|(s, _)| s.name == NOME).unwrap();
        assert!(spec.always_confirm && spec.require_confirmation);
        assert_eq!(spec.risk(), Risk::Write);
    }
}
