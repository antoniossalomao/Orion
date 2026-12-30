use crate::detector::{detect_vault_path, VaultConfig};
use crate::git::GitSync;
use crate::note::ConversationNote;
use crate::project::ProjectNote;
use crate::parser::{ParsedNote, VaultParser};
use crate::scanner::SecretScanner;
use crate::VaultError;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Pasta dos resumos da noite, relativa ao vault.
pub const NIGHT_SUMMARY_DIR: &str = "03 Recursos/Orion/Memória/Resumos da noite";

/// Uma nota lida para o resumo da noite: só o corpo (sem o frontmatter) e o título.
#[derive(Debug, Clone)]
pub struct ChangedNote {
    pub rel_path: String,
    pub title: String,
    pub body: String,
    pub modified_epoch: f64,
}

/// Estatísticas de notas do Vault.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultStats {
    pub total_notes: usize,
    pub private_notes: usize,
    pub archive_notes: usize,
    pub total_links: usize,
    pub total_tags: usize,
    pub last_commit: Option<String>,
}

/// Resultado de gravação de nota de conversa.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteConflict {
    pub original_path: String,
    pub proposed_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncResult {
    pub file_path: String,
    pub commit_hash: Option<String>,
    pub pushed: bool,
    pub warning: Option<String>,
    pub conflict: Option<NoteConflict>,
    pub unchanged: bool,
    /// SHA-256 do texto que o Orion pretendia gravar; o diário o guarda para saber se a nota
    /// continua intacta antes de atualizá-la (REGRAS.md: você é o administrador).
    #[serde(default)]
    pub content_sha256: String,
}

/// Sugestão de link para uma nota nova (projeto, área ou hub de conceito).
#[derive(Debug, Clone, serde::Serialize)]
pub struct LinkSuggestion {
    pub link: String,
    pub kind: String,
    pub rel_path: String,
    pub reason: String,
}

/// Gerenciador central de sincronização e memória do Vault (F06).
pub struct VaultManager {
    config: VaultConfig,
    git: Option<GitSync>,
    notes_cache: Arc<RwLock<HashMap<String, ParsedNote>>>,
}

static FULL_SYNC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Liga a sincronização completa antes de cada nota gravada (o servidor liga conforme a configuração;
/// biblioteca e testes ficam com ela desligada).
pub fn set_full_sync(on: bool) {
    FULL_SYNC.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn full_sync_enabled() -> bool {
    FULL_SYNC.load(std::sync::atomic::Ordering::Relaxed)
}

impl VaultManager {
    /// Sincronização completa com o GitHub (commit do que mudou, junção e envio). `None` se o vault
    /// não é um repositório Git.
    pub fn sync_all(&self) -> Result<Option<crate::FullSyncReport>, VaultError> {
        match &self.git {
            Some(git) => Ok(Some(git.sync_all()?)),
            None => Ok(None),
        }
    }

    /// Inicializa o VaultManager com auto-detecção ou caminho configurado.
    pub fn new(custom_path: Option<PathBuf>) -> Result<Self, VaultError> {
        let path = custom_path.or_else(detect_vault_path).ok_or_else(|| {
            VaultError::NotFound("Nenhum caminho de Vault encontrado".to_string())
        })?;

        if !path.is_dir() {
            return Err(VaultError::NotFound(path.display().to_string()));
        }

        let path = path.canonicalize()?;
        let git = match GitSync::new(&path) {
            Ok(git) => Some(git),
            Err(crate::GitError::NotAGitRepo) => None,
            Err(e) => return Err(e.into()),
        };
        let config = VaultConfig {
            path,
            remote_url: None,
            branch: "main".to_string(),
            auto_pull: true,
            auto_push: true,
        };

        Ok(Self {
            config,
            git,
            notes_cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// Só grava o arquivo, sem commit nem push: o diário não polui o histórico do seu vault.
    pub fn without_git(mut self) -> Self {
        self.git = None;
        self
    }

    pub fn config(&self) -> &VaultConfig {
        &self.config
    }

    /// Pull só por fast-forward, sem rebase, stash ou descarte de edições locais.
    pub fn pull(&self) -> Result<Option<String>, VaultError> {
        match &self.git {
            Some(git) if self.config.auto_pull => Ok(Some(git.pull(&self.config.branch)?)),
            _ => Ok(None),
        }
    }

    /// Nunca substitui um arquivo existente com conteúdo diferente (REGRAS.md: você é o administrador).
    /// Diferenças viram uma proposta separada, marcada como conflito, sem commit/push automático.
    pub fn save_conversation(&self, note: &ConversationNote) -> Result<SyncResult, VaultError> {
        self.save_note(note, None)
    }

    /// Diário de sessão: igual a `save_conversation`, mas atualiza a nota no lugar quando o arquivo
    /// ainda é exatamente a versão que o Orion gravou antes (`previous_sha256`). Se você editou a
    /// nota, ela é preservada e a versão nova vira proposta de conflito.
    pub fn save_diary(&self, note: &ConversationNote, previous_sha256: Option<&str>) -> Result<SyncResult, VaultError> {
        self.save_note(note, previous_sha256)
    }

    fn save_note(&self, note: &ConversationNote, replace_if: Option<&str>) -> Result<SyncResult, VaultError> {
        // Antes de gravar, o vault local alcança o GitHub; se falhar, a nota é gravada do mesmo jeito
        // e o aviso de push pendente cobre o resto.
        if full_sync_enabled() {
            if let Some(git) = &self.git {
                if let Err(e) = git.sync_all() {
                    tracing::warn!("vault: sincronização antes da nota falhou: {e}");
                }
            }
        }
        let md = note.to_markdown();
        let md_sha = format!("{:x}", Sha256::digest(md.as_bytes()));
        SecretScanner::scan(&md).map_err(|e| VaultError::SecretDetected(e.to_string()))?;
        let rel = Path::new("03 Recursos")
            .join("Orion")
            .join("Memória")
            .join(note.file_name());
        crate::validate::note(&self.config.path, note, &md, &rel)?;
        let target = crate::safe_path::checked(&self.config.path, &rel, true)?;
        let unchanged = match publish_new(&target, &md) {
            Ok(()) => false,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = crate::safe_path::read_note(&crate::safe_path::checked(
                    &self.config.path,
                    &rel,
                    false,
                )?)?;
                let own_previous = replace_if.is_some_and(|prev| prev == format!("{:x}", Sha256::digest(existing.as_bytes())));
                if existing != md && own_previous {
                    replace_note(&target, &md)?;
                    false
                } else if existing != md {
                    let proposal = format!("{md}\n> Conflito de edição. A versão anterior foi preservada. Revise as duas versões antes de publicar.\n");
                    let digest = format!("{:x}", Sha256::digest(proposal.as_bytes()));
                    let stem = rel
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .ok_or_else(|| VaultError::InvalidFormat("nome de nota inválido".into()))?;
                    let proposed_rel =
                        rel.with_file_name(format!("{stem} - conflito Orion {}.md", &digest[..20]));
                    let proposed =
                        crate::safe_path::checked(&self.config.path, &proposed_rel, false)?;
                    match publish_new(&proposed, &proposal) {
                        Ok(()) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            if crate::safe_path::read_note(&proposed)? != proposal {
                                return Err(VaultError::InvalidFormat("a proposta de conflito também foi editada; nenhum arquivo foi substituído".into()));
                            }
                        }
                        Err(e) => return Err(e.into()),
                    }
                    let original_path = rel.to_string_lossy().replace('\\', "/");
                    let proposed_path = proposed_rel.to_string_lossy().replace('\\', "/");
                    return Ok(SyncResult {
                        file_path: original_path.clone(), commit_hash: None, pushed: false, unchanged: false, content_sha256: md_sha,
                        warning: Some("Conflito de edição: as duas versões foram preservadas. Revise a original e a proposta; nenhuma foi enviada ao Git.".into()),
                        conflict: Some(NoteConflict { original_path, proposed_path }),
                    });
                } else {
                    true
                }
            }
            Err(e) => return Err(e.into()),
        };
        let path = rel.to_string_lossy().replace('\\', "/");
        let parsed = VaultParser::parse(&path, &md);
        self.notes_cache.write().insert(path.clone(), parsed);
        let mut result = SyncResult {
            file_path: path,
            commit_hash: None,
            pushed: false,
            warning: None,
            conflict: None,
            unchanged,
            content_sha256: md_sha,
        };
        self.commit_and_push(&rel, &md, &note.summary, &mut result);
        Ok(result)
    }

    /// Commit isolado da nota (índice do usuário preservado) e push só se o pai já estiver no remoto.
    fn commit_and_push(&self, rel: &Path, md: &str, message: &str, result: &mut SyncResult) {
        let Some(git) = &self.git else { return };
        match git.commit_note(rel, md, message) {
            Ok(commit) => {
                result.commit_hash = Some(commit.hash.clone());
                if commit.created && self.config.auto_push {
                    match git.push_note(&commit) {
                        Ok(_) => result.pushed = true,
                        Err(e) => result.warning = Some(format!("Nota commitada localmente; push pendente: {e}")),
                    }
                }
            }
            Err(e) => result.warning = Some(format!("Nota preservada localmente; commit pendente: {e}")),
        }
    }

    /// F08.06: cria `01 Projetos/<Nome>/<Nome>.md` ao criar o projeto. Nunca sobrescreve: se a nota
    /// já existe (mesmo editada por você), ela fica como está e o resultado vem com `unchanged`.
    pub fn create_project_note(&self, note: &ProjectNote) -> Result<SyncResult, VaultError> {
        let md = note.to_markdown()?;
        SecretScanner::scan(&md).map_err(|e| VaultError::SecretDetected(e.to_string()))?;
        let rel = note.rel_path();
        let target = crate::safe_path::checked(&self.config.path, &rel, true)?;
        let unchanged = match publish_new(&target, &md) {
            Ok(()) => false,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => true,
            Err(e) => return Err(e.into()),
        };
        let path = rel.to_string_lossy().replace('\\', "/");
        self.notes_cache.write().insert(path.clone(), VaultParser::parse(&path, &md));
        let mut result = SyncResult {
            file_path: path,
            commit_hash: None,
            pushed: false,
            warning: None,
            conflict: None,
            unchanged,
            content_sha256: format!("{:x}", Sha256::digest(md.as_bytes())),
        };
        if !unchanged {
            self.commit_and_push(&rel, &md, &format!("Orion: nota do projeto {}", note.name.trim()), &mut result);
        }
        Ok(result)
    }

    /// F06.15: grava (ou substitui) um relatório em `03 Recursos/Relatórios de Mudanças`. Devolve o caminho.
    /// F02.24: com segredo ou dado pessoal no texto, nada é gravado.
    pub fn publish_report(&self, name: &str, markdown: &str) -> Result<String, VaultError> {
        SecretScanner::scan(markdown).map_err(|e| VaultError::SecretDetected(e.to_string()))?;
        let rel = Path::new("03 Recursos").join("Relatórios de Mudanças").join(format!("{}.md", crate::note::sanitize_filename(name)));
        let target = crate::safe_path::checked(&self.config.path, &rel, true)?;
        replace_note(&target, markdown)?;
        Ok(rel.to_string_lossy().replace('\\', "/"))
    }

    /// F06.15: acrescenta uma linha ao relatório da sessão da conversa; cria com `header` se não existir.
    /// F02.24: com segredo ou dado pessoal no resultado, o arquivo fica como estava.
    pub fn append_report(&self, name: &str, header: &str, line: &str) -> Result<String, VaultError> {
        let rel = Path::new("03 Recursos").join("Relatórios de Mudanças").join(format!("{}.md", crate::note::sanitize_filename(name)));
        let target = crate::safe_path::checked(&self.config.path, &rel, true)?;
        // só arquivo inexistente começa pelo cabeçalho: erro de leitura (ex.: texto fora de UTF-8)
        // não pode virar sobrescrita do relatório que já existe
        let current = match std::fs::read_to_string(&target) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => header.to_string(),
            Err(e) => return Err(e.into()),
        };
        let md = format!("{current}{line}\n");
        SecretScanner::scan(&md).map_err(|e| VaultError::SecretDetected(e.to_string()))?;
        replace_note(&target, &md)?;
        Ok(rel.to_string_lossy().replace('\\', "/"))
    }

    /// F09.05: exporta o "Você fez" do dia para `03 Recursos/Orion/Memória/Diário/<data> - Você fez[ - <projeto>].md`.
    /// Nunca sobrescreve (se já existe, devolve `unchanged`) e não faz commit nem push.
    pub fn save_daily_report(&self, date_str: &str, hora: &str, scope: Option<&str>, markdown: &str) -> Result<SyncResult, VaultError> {
        chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d").map_err(|_| VaultError::InvalidFormat("data inválida; use AAAA-MM-DD".into()))?;
        if chrono::NaiveTime::parse_from_str(hora, "%H:%M").is_err() {
            return Err(VaultError::InvalidFormat("hora inválida; use HH:MM".into()));
        }
        let md = format!(
            "---\ntype: conversa\ndate: {date_str}\nhora: \"{hora}\"\nfonte: orion\nprojeto: \"[[Orion]]\"\ntags: [orion, diario]\nresumo: Relatório diário Você fez\n---\n\n{markdown}"
        );
        SecretScanner::scan(&md).map_err(|e| VaultError::SecretDetected(e.to_string()))?;
        // Um arquivo por dia e por escopo: o relatório de um projeto não pode ser confundido com o pessoal.
        let name = match scope.map(crate::note::sanitize_filename).filter(|n| !n.is_empty()) {
            Some(n) => format!("{date_str} - Você fez - {n}.md"),
            None => format!("{date_str} - Você fez.md"),
        };
        let rel = Path::new("03 Recursos").join("Orion").join("Memória").join("Diário").join(name);
        let target = crate::safe_path::checked(&self.config.path, &rel, true)?;
        let unchanged = match publish_new(&target, &md) {
            Ok(()) => false,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => true,
            Err(e) => return Err(e.into()),
        };
        Ok(SyncResult {
            file_path: rel.to_string_lossy().replace('\\', "/"),
            commit_hash: None,
            pushed: false,
            warning: None,
            conflict: None,
            unchanged,
            content_sha256: format!("{:x}", Sha256::digest(md.as_bytes())),
        })
    }

    /// Resumo semanal: uma nota por semana ISO em `Memória/Diário`, nunca sobrescreve uma existente.
    pub fn save_weekly_report(&self, monday: &str, hora: &str, markdown: &str) -> Result<SyncResult, VaultError> {
        use chrono::Datelike;
        let day = chrono::NaiveDate::parse_from_str(monday, "%Y-%m-%d").map_err(|_| VaultError::InvalidFormat("data inválida; use AAAA-MM-DD".into()))?;
        if chrono::NaiveTime::parse_from_str(hora, "%H:%M").is_err() {
            return Err(VaultError::InvalidFormat("hora inválida; use HH:MM".into()));
        }
        let iso = day.iso_week();
        let md = format!(
            "---\ntype: conversa\ndate: {monday}\nhora: \"{hora}\"\nfonte: orion\nprojeto: \"[[Orion]]\"\ntags: [orion, diario, semanal]\nresumo: Resumo semanal {}-W{:02}\n---\n\n{markdown}",
            iso.year(), iso.week()
        );
        SecretScanner::scan(&md).map_err(|e| VaultError::SecretDetected(e.to_string()))?;
        let name = format!("{}-W{:02} - Resumo semanal.md", iso.year(), iso.week());
        let rel = Path::new("03 Recursos").join("Orion").join("Memória").join("Diário").join(name);
        let target = crate::safe_path::checked(&self.config.path, &rel, true)?;
        let unchanged = match publish_new(&target, &md) {
            Ok(()) => false,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => true,
            Err(e) => return Err(e.into()),
        };
        Ok(SyncResult {
            file_path: rel.to_string_lossy().replace('\\', "/"),
            commit_hash: None,
            pushed: false,
            warning: None,
            conflict: None,
            unchanged,
            content_sha256: format!("{:x}", Sha256::digest(md.as_bytes())),
        })
    }

    /// Resumo da noite: uma nota por noite em `Memória/Resumos da noite`, nunca sobrescreve uma existente
    /// (se já existe, devolve `unchanged`) e não faz commit nem push. REGRAS.md: o Orion nunca sobrescreve o
    /// que você editou; o resumo é nota nova e as notas lidas não mudam.
    pub fn save_night_summary(&self, date_str: &str, hora: &str, notes_read: usize, markdown: &str) -> Result<SyncResult, VaultError> {
        chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d").map_err(|_| VaultError::InvalidFormat("data inválida; use AAAA-MM-DD".into()))?;
        if chrono::NaiveTime::parse_from_str(hora, "%H:%M").is_err() {
            return Err(VaultError::InvalidFormat("hora inválida; use HH:MM".into()));
        }
        let md = format!(
            "---\ntype: resumo\ndate: {date_str}\nhora: \"{hora}\"\nfonte: orion\ngerado_por: modelo-local\nnotas_lidas: {notes_read}\nprojeto: \"[[Orion]]\"\ntags: [orion, resumo-da-noite]\nresumo: Resumo da noite de {date_str}\n---\n\n{markdown}"
        );
        SecretScanner::scan(&md).map_err(|e| VaultError::SecretDetected(e.to_string()))?;
        let rel = Path::new(NIGHT_SUMMARY_DIR).join(format!("{date_str} - Resumo da noite.md"));
        let target = crate::safe_path::checked(&self.config.path, &rel, true)?;
        let unchanged = match publish_new(&target, &md) {
            Ok(()) => false,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => true,
            Err(e) => return Err(e.into()),
        };
        Ok(SyncResult {
            file_path: rel.to_string_lossy().replace('\\', "/"),
            commit_hash: None,
            pushed: false,
            warning: None,
            conflict: None,
            unchanged,
            content_sha256: format!("{:x}", Sha256::digest(md.as_bytes())),
        })
    }

    /// Notas `.md` alteradas no intervalo `[since, until)` (segundos desde 1970), da mais antiga para a mais
    /// nova, no máximo `limit`. Ficam de fora: pastas ocultas e atalhos (como na indexação), notas privadas
    /// (tag `privado`, `.private`, `Pessoal`), o arquivo morto (`04 Arquivo`), os próprios resumos da noite,
    /// os prefixos em `skip_prefixes` e qualquer nota com cara de segredo (REGRAS.md: segredos nunca em log,
    /// audit ou processo filho; o modelo nem chega a ver).
    pub fn notes_changed_between(&self, since: f64, until: f64, skip_prefixes: &[String], limit: usize) -> Vec<ChangedNote> {
        let root = self.config.path.clone();
        let Ok(files) = walk_md_files(&root) else { return vec![] };
        let mut found: Vec<(f64, PathBuf, String)> = vec![];
        for file in files {
            let Ok(rel) = file.strip_prefix(&root) else { continue };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.starts_with(NIGHT_SUMMARY_DIR) || skip_prefixes.iter().any(|p| !p.is_empty() && rel_str.starts_with(p.as_str())) {
                continue;
            }
            let Some(modified) = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()) else { continue };
            if modified < since || modified >= until {
                continue;
            }
            found.push((modified, file, rel_str));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut notes = vec![];
        for (modified, file, rel_str) in found {
            if notes.len() >= limit {
                break;
            }
            let Ok(content) = crate::safe_path::read_note(&file) else { continue };
            let parsed = VaultParser::parse(&rel_str, &content);
            if parsed.metadata.is_private || parsed.metadata.is_archive || SecretScanner::scan(&content).is_err() {
                continue;
            }
            let body = parsed.body_content.trim().to_string();
            if body.is_empty() {
                continue;
            }
            notes.push(ChangedNote { rel_path: rel_str, title: parsed.metadata.title, body, modified_epoch: modified });
        }
        notes
    }

    /// Faz uma indexação rápida de todas as notas `.md` do Vault.
    pub fn index_all(&self) -> Result<VaultStats, VaultError> {
        let mut cache = self.notes_cache.write();
        cache.clear();

        let mut total_notes = 0;
        let mut private_notes = 0;
        let mut archive_notes = 0;
        let mut total_links = 0;
        let mut all_tags = std::collections::HashSet::new();

        self.scan_dir(&self.config.path, &mut |rel_path, content| {
            let parsed = VaultParser::parse(&rel_path, &content);
            if parsed.metadata.is_private {
                private_notes += 1;
            }
            if parsed.metadata.is_archive {
                archive_notes += 1;
            }
            total_links += parsed.metadata.wikilinks.len();
            for t in &parsed.metadata.tags {
                all_tags.insert(t.clone());
            }
            total_notes += 1;
            cache.insert(rel_path, parsed);
        })?;

        let last_commit = self.git.as_ref().and_then(|g| g.head_commit_hash().ok());

        Ok(VaultStats {
            total_notes,
            private_notes,
            archive_notes,
            total_links,
            total_tags: all_tags.len(),
            last_commit,
        })
    }

    /// Cópia das notas indexadas, em ordem de caminho (F24: estudo e mapa de lacunas). Chame `index_all` antes.
    pub fn notes(&self) -> Vec<ParsedNote> {
        let mut v: Vec<ParsedNote> = self.notes_cache.read().values().cloned().collect();
        v.sort_by(|a, b| a.metadata.rel_path.cmp(&b.metadata.rel_path));
        v
    }

    /// Busca textual rápida no cache de notas parseadas.
    pub fn search(&self, query: &str) -> Vec<ParsedNote> {
        let q = query.to_lowercase();
        let cache = self.notes_cache.read();

        let mut matches = Vec::new();
        for note in cache.values() {
            if note.metadata.title.to_lowercase().contains(&q)
                || note
                    .metadata
                    .tags
                    .iter()
                    .any(|t| t.to_lowercase().contains(&q))
                || note
                    .metadata
                    .wikilinks
                    .iter()
                    .any(|l| l.to_lowercase().contains(&q))
                || note.body_content.to_lowercase().contains(&q)
            {
                matches.push(note.clone());
            }
        }

        // Ordena: primeiro não-arquivados, depois por tamanho
        matches.sort_by(|a, b| {
            a.metadata
                .is_archive
                .cmp(&b.metadata.is_archive)
                .then(b.metadata.char_count.cmp(&a.metadata.char_count))
        });

        matches
    }

    /// Sugere onde ligar uma nota nova (regra "não criar ilhas" do vault): projetos, áreas e hubs de
    /// conceito cujo nome, tags ou título aparecem no texto. Só leitura do índice; não grava nada.
    pub fn suggest_links(&self, title: &str, text: &str, tags: &[String], limit: usize) -> Vec<LinkSuggestion> {
        fn tokens(s: &str) -> std::collections::HashSet<String> {
            s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|t| t.chars().count() >= 3).map(String::from).collect()
        }
        let mut entrada = tokens(title);
        entrada.extend(tokens(text));
        entrada.extend(tags.iter().flat_map(|t| tokens(t)));
        let texto_baixo = format!("{title} {text}").to_lowercase();
        let cache = self.notes_cache.read();
        let mut achados: Vec<(u32, LinkSuggestion)> = vec![];
        for note in cache.values() {
            let rel = note.metadata.rel_path.replace('\\', "/");
            let tipo = if rel.starts_with("01 Projetos/") {
                "projeto"
            } else if rel.starts_with("02 Areas/") {
                "area"
            } else if rel.starts_with("03 Recursos/Conceitos/") {
                "hub"
            } else {
                continue;
            };
            let Some(stem) = Path::new(&rel).file_stem().and_then(|s| s.to_str()).map(String::from) else { continue };
            // Projeto/área: só a nota raiz (`<Nome>/<Nome>.md`), não as notas internas.
            if tipo != "hub" && !rel.ends_with(&format!("/{stem}/{stem}.md")) {
                continue;
            }
            if note.metadata.is_archive || rel.starts_with("04 Arquivo/") {
                continue;
            }
            let mut pontos = 0u32;
            let mut motivos: Vec<String> = vec![];
            if texto_baixo.contains(&stem.to_lowercase()) {
                pontos += 6;
                motivos.push(format!("o texto cita \"{stem}\""));
            }
            let nome = tokens(&stem);
            let em_comum = nome.intersection(&entrada).count() as u32;
            if em_comum > 0 {
                pontos += 3 * em_comum;
                motivos.push("palavras do nome aparecem na nota".into());
            }
            let tags_em_comum: Vec<&String> = note.metadata.tags.iter().filter(|t| entrada.contains(&t.to_lowercase())).collect();
            if !tags_em_comum.is_empty() {
                pontos += 2 * tags_em_comum.len() as u32;
                motivos.push(format!("tags em comum: {}", tags_em_comum.iter().take(3).map(|t| t.as_str()).collect::<Vec<_>>().join(", ")));
            }
            if pontos > 0 {
                achados.push((pontos, LinkSuggestion { link: format!("[[{stem}]]"), kind: tipo.into(), rel_path: rel, reason: motivos.join("; ") }));
            }
        }
        achados.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.link.cmp(&b.1.link)));
        achados.into_iter().take(limit.clamp(1, 20)).map(|a| a.1).collect()
    }

    /// Notas-ilha: sem link para fora e sem link vindo de outra nota. Ignora modelos, Home e arquivo morto.
    pub fn orphans(&self) -> Vec<String> {
        let cache = self.notes_cache.read();
        let mut recebidos: std::collections::HashSet<String> = std::collections::HashSet::new();
        for note in cache.values() {
            for l in note.metadata.wikilinks.iter().cloned().chain(frontmatter_links(&note.raw_content)) {
                recebidos.insert(l.split(['|', '#']).next().unwrap_or(&l).trim().to_lowercase());
            }
        }
        let mut ilhas: Vec<String> = cache
            .values()
            .filter(|n| {
                let rel = n.metadata.rel_path.replace('\\', "/");
                !(rel.starts_with("Templates/") || rel.starts_with("04 Arquivo/") || rel.starts_with("scripts/") || rel == "Home.md" || n.metadata.is_archive)
            })
            .filter(|n| {
                let stem = Path::new(&n.metadata.rel_path).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                // Link com pasta ([[Pasta/Nota]]) conta pelo caminho relativo sem a extensão.
                let caminho = n.metadata.rel_path.replace('\\', "/").trim_end_matches(".md").to_lowercase();
                n.metadata.wikilinks.is_empty() && frontmatter_links(&n.raw_content).is_empty() && !recebidos.contains(&stem) && !recebidos.contains(&n.metadata.title.to_lowercase()) && !recebidos.contains(&caminho)
            })
            .map(|n| n.metadata.rel_path.replace('\\', "/"))
            .collect();
        ilhas.sort();
        ilhas.truncate(200);
        ilhas
    }

    /// Grafo do vault no formato da tela Memória: `t` (tipos), `f` (pastas), `n` (notas como
    /// `[nome, tipo, pasta, data, status, tags, x, y, caminho]`) e `e` (pares de índices ligados).
    /// Notas privadas ficam de fora. Chame `index_all` antes.
    pub fn graph(&self, limit: usize) -> serde_json::Value {
        let cache = self.notes_cache.read();
        let mut notes: Vec<&ParsedNote> = cache.values().filter(|n| !n.metadata.is_private).collect();
        notes.sort_by(|a, b| a.metadata.rel_path.cmp(&b.metadata.rel_path));
        notes.truncate(limit);
        let rel = |n: &ParsedNote| n.metadata.rel_path.replace('\\', "/");
        let mut folders: Vec<String> = Vec::new();
        let mut folder_idx: HashMap<String, usize> = HashMap::new();
        let mut by_name: HashMap<String, usize> = HashMap::new();
        let mut nodes = Vec::with_capacity(notes.len());
        for (i, n) in notes.iter().enumerate() {
            let path = rel(n);
            let (folder, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
            let stem = file.trim_end_matches(".md").to_string();
            let fi = *folder_idx.entry(folder.to_string()).or_insert_with(|| {
                folders.push(folder.to_string());
                folders.len() - 1
            });
            for key in [stem.to_lowercase(), path.trim_end_matches(".md").to_lowercase(), n.metadata.title.to_lowercase()] {
                by_name.entry(key).or_insert(i);
            }
            let fm = &n.metadata.frontmatter;
            let date = fm
                .date
                .as_deref()
                .map(|d| d.trim().chars().take(10).collect::<String>())
                .filter(|d| d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-')
                .or_else(|| n.metadata.last_modified_epoch.and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.format("%Y-%m-%d").to_string()))
                .unwrap_or_default();
            let (x, y) = spread(&path);
            nodes.push(serde_json::json!([
                stem,
                graph_kind(&fm.note_type, &path),
                fi,
                date,
                fm.status.clone().unwrap_or_default(),
                n.metadata.tags.join(" "),
                x,
                y,
                path
            ]));
        }
        let mut edges = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (i, n) in notes.iter().enumerate() {
            for l in n.metadata.wikilinks.iter().cloned().chain(frontmatter_links(&n.raw_content)) {
                let key = l.split(['|', '#']).next().unwrap_or(&l).trim().trim_end_matches(".md").to_lowercase();
                if let Some(&j) = by_name.get(&key) {
                    if i != j && seen.insert((i.min(j), i.max(j))) {
                        edges.push(i);
                        edges.push(j);
                    }
                }
            }
        }
        serde_json::json!({"t": GRAPH_KINDS, "f": folders, "n": nodes, "e": edges})
    }

    fn scan_dir<F>(&self, root: &Path, callback: &mut F) -> Result<(), VaultError>
    where
        F: FnMut(String, String),
    {
        for entry in walk_md_files(root)? {
            if let Ok(rel) = entry.strip_prefix(root) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                // Pular diretórios internos do git ou lixeira
                if rel_str.starts_with(".git") || rel_str.starts_with(".obsidian") {
                    continue;
                }
                if let Ok(content) = crate::safe_path::read_note(&entry) {
                    callback(rel_str, content);
                }
            }
        }
        Ok(())
    }
}

// Publicação atômica sem substituir destino: até uma edição concorrente fica preservada.
fn publish_new(path: &Path, content: &str) -> Result<(), std::io::Error> {
    let mut file = tempfile::NamedTempFile::new_in(
        path.parent()
            .ok_or_else(|| std::io::Error::other("pasta inválida"))?,
    )?;
    file.write_all(content.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

/// Troca atômica de uma nota que o Orion mesmo gravou e que continua intacta.
fn replace_note(path: &Path, content: &str) -> Result<(), std::io::Error> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(|| std::io::Error::other("pasta inválida"))?)?;
    file.write_all(content.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn walk_md_files(dir: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    let mut files = Vec::new();
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir)? {
            // uma entrada ou subpasta sem permissão não derruba a indexação do vault inteiro
            let Ok(entry) = entry else { continue };
            let p = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
            if meta.file_type().is_symlink() {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    continue;
                }
            }
            if meta.is_dir() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if !name.starts_with('.') {
                    match walk_md_files(&p) {
                        Ok(sub) => files.extend(sub),
                        Err(e) => tracing::warn!("vault: pasta ignorada na indexação ({})", e.kind()),
                    }
                }
            } else if p.extension().and_then(|s| s.to_str()) == Some("md") {
                files.push(p);
            }
        }
    }
    Ok(files)
}

/// Links `[[Nota]]` escritos no frontmatter (propriedades como `projeto: "[[Orion]]"`). O parser só
/// extrai os do corpo, mas uma nota ligada por propriedade não é uma ilha.
fn frontmatter_links(raw: &str) -> Vec<String> {
    let Some(rest) = raw.strip_prefix("---\n").or_else(|| raw.strip_prefix("---\r\n")) else { return vec![] };
    let Some(end) = rest.find("\n---") else { return vec![] };
    let mut links = vec![];
    let mut texto = &rest[..end];
    while let Some(i) = texto.find("[[") {
        let Some(j) = texto[i + 2..].find("]]") else { break };
        let alvo = texto[i + 2..i + 2 + j].trim();
        if !alvo.is_empty() {
            links.push(alvo.to_string());
        }
        texto = &texto[i + 2 + j + 2..];
    }
    links
}

/// Tipos da tela Memória, na ordem das cores e dos filtros dela.
const GRAPH_KINDS: [&str; 7] = ["projeto", "area", "conceito", "pesquisa", "recurso", "conversa", "relatorio"];

/// Tipo da nota pelo `type` do frontmatter (com ou sem acento); sem ele, conversas e relatórios do Orion
/// pela pasta e o resto como recurso.
fn graph_kind(note_type: &str, path: &str) -> usize {
    let t: String = note_type
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect();
    let base = t.split(['-', '_', ' ']).next().unwrap_or("");
    match base {
        "projeto" | "project" => 0,
        "area" => 1,
        "conceito" | "concept" | "moc" => 2,
        "pesquisa" | "research" => 3,
        "recurso" | "resource" | "referencia" => 4,
        "conversa" | "conversation" | "chat" => 5,
        "relatorio" | "report" | "diario" => 6,
        _ => {
            let p = path.to_lowercase();
            if p.contains("relatório") || p.contains("relatorio") {
                6
            } else if p.contains("/memória/") || p.contains("/memoria/") {
                5
            } else {
                4
            }
        }
    }
}

/// Posição inicial estável (a mesma a cada abertura) a partir do caminho; as forças assentam o resto.
fn spread(path: &str) -> (i64, i64) {
    let h = path.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    (((h & 0xffff) as i64 * 800 / 0xffff) - 400, (((h >> 16) & 0xffff) as i64 * 800 / 0xffff) - 400)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_vault_manager_save_and_scan() {
        let dir = tempdir().unwrap();
        let vault_path = dir.path().to_path_buf();

        std::fs::create_dir_all(vault_path.join("01 Projetos/Orion")).unwrap();
        std::fs::write(
            vault_path.join("01 Projetos/Orion/Orion.md"),
            "---\ntype: projeto\n---\n# Orion",
        )
        .unwrap();
        let mgr = VaultManager::new(Some(vault_path.clone())).unwrap();

        let note = ConversationNote {
            date_str: "2026-10-17".to_string(),
            time_str: "03:50".to_string(),
            project_name: "Orion".to_string(),
            title: "Teste F06".to_string(),
            summary: "Resumo do teste de sincronização nativa.".to_string(),
            tags: vec!["orion".to_string(), "teste".to_string()],
            dialogue_markdown: "Olá\n\nOi".to_string(),
            decisions: vec![],
        };

        let res = mgr.save_conversation(&note).unwrap();
        assert!(vault_path.join(&res.file_path).exists());

        let stats = mgr.index_all().unwrap();
        assert_eq!(stats.total_notes, 2);

        let results = mgr.search("sincronização");
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn grafo_do_vault_liga_notas_e_esconde_privadas() {
        let dir = tempdir().unwrap();
        let v = dir.path();
        std::fs::create_dir_all(v.join("01 Projetos/Orion")).unwrap();
        std::fs::write(v.join("01 Projetos/Orion/Orion.md"), "---\ntype: projeto\ndate: 2026-10-01\nstatus: ativo\n---\n# Orion\nVer [[Ideias]] e [[Ideias|de novo]].").unwrap();
        std::fs::write(v.join("Ideias.md"), "---\ntype: conceito\nprojeto: \"[[Orion]]\"\n---\nTexto").unwrap();
        std::fs::write(v.join("Diário.md"), "---\ntype: recurso\ntags: [privado]\n---\nsegredo [[Orion]]").unwrap();
        let mgr = VaultManager::new(Some(v.to_path_buf())).unwrap().without_git();
        mgr.index_all().unwrap();
        let g = mgr.graph(5000);
        let n = g["n"].as_array().unwrap();
        assert_eq!(n.len(), 2, "privada fica de fora");
        let orion = n.iter().find(|x| x[0] == "Orion").unwrap();
        assert_eq!(orion[1], 0);
        assert_eq!(orion[3], "2026-10-01");
        assert_eq!(orion[4], "ativo");
        assert_eq!(orion[8], "01 Projetos/Orion/Orion.md");
        assert_eq!(g["f"][orion[2].as_u64().unwrap() as usize], "01 Projetos/Orion");
        assert_eq!(g["e"].as_array().unwrap().len(), 2, "um link só, sem repetir");
        assert_eq!(g["t"].as_array().unwrap().len(), 7);
    }

    #[test]
    fn tipo_pela_propriedade_ou_pela_pasta() {
        assert_eq!(graph_kind("Área", "x.md"), 1);
        assert_eq!(graph_kind("relatório-diário", "x.md"), 6);
        assert_eq!(graph_kind("", "03 Recursos/Orion/Memória/2026-10-17 conversa.md"), 5);
        assert_eq!(graph_kind("", "Notas soltas.md"), 4);
    }
}
