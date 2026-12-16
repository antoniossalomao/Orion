//! Pedidos da janela que faltavam atendente: desfazer, decidir o diff e terminal.
//!
//! - `desfazer {id}`: ids `u-…` são escritas do Orion com recibo (F04.13, `orion_core::desfazer`).
//! - `diff_decidir {id,allow}`: decide a aprovação pendente mostrada na aba Diff (a mesma de `aprovar`).
//! - Painel de contexto: árvore da pasta do projeto, alterados pelo `git status` e o branch.
//! - `terminal {cmd,confirmed}` → `{lines, confirm}`: roda pelo `/terminal/run` (comando seu; o que não é
//!   leitura provada volta pedindo confirmação, REGRAS.md: shell só roda sem confirmação o que é leitura provada).
//! - Terminal ao vivo (`/terminal/vivo`, F11.02): `term_abrir {cols,rows,pasta,confirmado}` → `{id}` ou
//!   `{confirmar,motivo}`; `term_escrever {id,dados}`; `term_colar {id,bracketed}` (cola a área de transferência);
//!   `term_tamanho {id,cols,rows}`; `term_ler {id}` → `{dados(base64),fim,codigo,motivo}`; `term_fechar {id}`.
//!   Só a janela fala com ele (REGRAS.md: terminal ao vivo é você digitando; o Orion não escreve nele).
use crate::janela::Janela;
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// Linhas do diff mostradas por arquivo pendente.
const MAX_DIFF: usize = 400;

impl Janela {
    pub(crate) async fn trabalho(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "desfazer" => self.desfazer(s(arg, "id")).await,
            "diff_decidir" => {
                let id = s(arg, "id");
                if id.is_empty() {
                    Err("Nenhuma alteração pendente nesta conversa.".into())
                } else {
                    self.aprovar(id, arg["allow"].as_bool().unwrap_or(false)).await.map(|_| Value::Null)
                }
            }
            "terminal" => self.terminal(s(arg, "cmd"), arg["confirmed"].as_bool().unwrap_or(false)).await,
            "term_abrir" => {
                let body = json!({"cols":arg["cols"].as_u64().unwrap_or(80).min(500),"rows":arg["rows"].as_u64().unwrap_or(24).min(200),
                    "pasta":s(arg,"pasta"),"confirmado":arg["confirmado"].as_bool().unwrap_or(false)});
                self.api.post("/terminal/vivo", body).await
            }
            "term_escrever" => match id_terminal(arg) {
                Ok(id) => self.api.post(&format!("/terminal/vivo/{id}/escrever"), json!({"dados":s(arg,"dados")})).await.map(|_| Value::Null),
                Err(e) => Err(e),
            },
            "term_colar" => self.term_colar(arg).await,
            "term_tamanho" => match id_terminal(arg) {
                Ok(id) => self.api.post(&format!("/terminal/vivo/{id}/tamanho"), json!({"cols":arg["cols"].as_u64().unwrap_or(80).min(500),"rows":arg["rows"].as_u64().unwrap_or(24).min(200)})).await.map(|_| Value::Null),
                Err(e) => Err(e),
            },
            "term_ler" => match id_terminal(arg) {
                Ok(id) => self.api.post(&format!("/terminal/vivo/{id}/ler"), json!({})).await,
                Err(e) => Err(e),
            },
            "term_fechar" => match id_terminal(arg) {
                Ok(id) => self.api.post(&format!("/terminal/vivo/{id}/fechar"), json!({})).await.map(|_| Value::Null),
                Err(e) => Err(e),
            },
            _ => return self.isso(op, arg).await,
        })
    }

    async fn desfazer(&self, id: &str) -> Result<Value, String> {
        let Some(real) = id.strip_prefix("u-") else { return Err("Esta ação não tem desfazer.".into()) };
        let v = self.api.post(&format!("/desfazer/{real}"), json!({})).await?;
        Ok(json!({"aviso":s(&v,"aviso")}))
    }

    async fn terminal(&self, cmd: &str, confirmed: bool) -> Result<Value, String> {
        let v = self.api.post("/terminal/run", json!({"command":cmd,"confirmed":confirmed})).await?;
        Ok(map_terminal(&v))
    }

    /// Cola a área de transferência no terminal ao vivo, com o colar entre colchetes quando o shell pediu
    /// (o PowerShell então não roda cada linha ao colar).
    async fn term_colar(&self, arg: &Value) -> Result<Value, String> {
        let id = id_terminal(arg)?;
        let texto = tokio::task::spawn_blocking(|| arboard::Clipboard::new().and_then(|mut c| c.get_text())).await.map_err(|e| e.to_string())?;
        let texto = match texto {
            Ok(t) => t,
            Err(arboard::Error::ContentNotAvailable) => return Ok(Value::Null),
            Err(_) => return Err("Não consegui ler a área de transferência.".into()),
        };
        let dados = para_colar(&texto, arg["bracketed"].as_bool().unwrap_or(false));
        if dados.is_empty() {
            return Ok(Value::Null);
        }
        if dados.len() > orion_term::MAX_ESCRITA {
            return Err("Texto grande demais para colar no terminal.".into());
        }
        self.api.post(&format!("/terminal/vivo/{id}/escrever"), json!({"dados":dados})).await.map(|_| Value::Null)
    }

    /// Escritas do Orion que ainda podem ser desfeitas, no formato da lista de atividade.
    pub(crate) async fn atos_desfazer(&self) -> Vec<Value> {
        let v = self.api.get("/desfazer").await.unwrap_or(Value::Null);
        map_desfazer(&v)
    }

    /// Projeto da conversa: `(nome, pasta)` pelo id que o contexto da sessão traz.
    pub(crate) async fn projeto(&self, project_id: &str) -> (String, String) {
        if project_id.is_empty() {
            return Default::default();
        }
        let v = self.api.get("/projects").await.unwrap_or(Value::Null);
        v.as_array().and_then(|a| a.iter().find(|p| s(p, "id") == project_id)).map(|p| (s(p, "name").to_string(), s(p, "root").to_string())).unwrap_or_default()
    }

    /// Aba Diff: escritas de arquivo aguardando aprovação nesta conversa.
    pub(crate) async fn diff_pendente(&self, sessao: &str) -> (Value, Vec<String>, String) {
        let v = self.api.get("/approvals").await.unwrap_or(Value::Null);
        map_diff(&v, sessao)
    }
}

/// Id da sessão do terminal ao vivo, só letras e números (a rota confere de novo).
fn id_terminal(arg: &Value) -> Result<String, String> {
    let id = s(arg, "id");
    if id.is_empty() || id.len() > 16 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Este terminal já foi fechado.".into());
    }
    Ok(id.to_string())
}

/// Texto colado como o terminal espera: quebras de linha viram Enter (`\r`); com o modo de colar entre
/// colchetes ligado pelo shell, vai entre `ESC[200~` e `ESC[201~`, e marcas de fim de colagem no próprio
/// texto saem (senão o resto viraria teclas soltas).
pub(crate) fn para_colar(texto: &str, bracketed: bool) -> String {
    let t = texto.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        format!("\x1b[200~{}\x1b[201~", t.replace("\x1b[201~", "").replace("\x1b[200~", ""))
    } else {
        t
    }
}

/// Pastas que a árvore do painel não abre (geradas ou internas).
const PULAR: [&str; 6] = [".git", "target", "node_modules", ".venv", "__pycache__", "dist"];
/// Teto de itens da árvore e profundidade.
const MAX_ARVORE: usize = 400;
const MAX_PROFUNDIDADE: usize = 3;

/// Git do painel: só leitura, sem `fsmonitor` nem trava opcional (REGRAS.md: Git roda sem `fsmonitor`).
fn git(root: &std::path::Path, args: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new("git");
    c.arg("-C").arg(root).args(["-c", "core.fsmonitor=false"]).args(args).env("GIT_OPTIONAL_LOCKS", "0").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Arquivos alterados segundo o `git status` (caminhos com `/`).
pub(crate) fn alterados(porcelana: &str) -> Vec<String> {
    porcelana
        .lines()
        .filter(|l| l.len() > 3)
        .map(|l| {
            let p = &l[3..];
            p.rsplit_once(" -> ").map(|x| x.1).unwrap_or(p).trim_matches('"').replace('\\', "/")
        })
        .collect()
}

/// Aba Arquivos: árvore da pasta do projeto (até 3 níveis), com `M` nos alterados; e o branch.
pub(crate) fn arvore(root: &std::path::Path) -> (Vec<Value>, Vec<String>, String) {
    let mudados = git(root, &["status", "--porcelain", "--untracked-files=normal"]).map(|s| alterados(&s)).unwrap_or_default();
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).map(|s| s.trim().to_string()).unwrap_or_default();
    let mut nos = vec![];
    visitar(root, "", 0, &mudados, &mut nos);
    (nos, mudados, branch)
}

/// Percorre em profundidade: cada pasta é seguida do que tem dentro; pastas antes dos arquivos.
fn visitar(dir: &std::path::Path, rel: &str, nivel: usize, mudados: &[String], nos: &mut Vec<Value>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut itens: Vec<(bool, String, std::path::PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().into_owned();
            let tipo = e.file_type().ok()?;
            (!tipo.is_symlink()).then(|| (tipo.is_dir(), nome, e.path()))
        })
        .filter(|(d, n, _)| !(*d && (PULAR.contains(&n.as_str()) || n.starts_with('.'))))
        .collect();
    itens.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    for (eh_dir, nome, caminho) in itens {
        if nos.len() >= MAX_ARVORE {
            return;
        }
        let p = if rel.is_empty() { nome } else { format!("{rel}/{nome}") };
        let modificado = if eh_dir { mudados.iter().any(|m| m.starts_with(&format!("{p}/"))) } else { mudados.contains(&p) };
        nos.push(json!({"path":p,"dir":eh_dir,"modified":modificado}));
        if eh_dir && nivel + 1 < MAX_PROFUNDIDADE {
            visitar(&caminho, &p, nivel + 1, mudados, nos);
        }
    }
}

pub(crate) fn map_terminal(v: &Value) -> Value {
    if v["confirmar"].as_bool() == Some(true) {
        return json!({"lines":[format!("Confirme: {}. Pressione Enter de novo para rodar.", s(v,"motivo"))],"confirm":true});
    }
    let mut lines: Vec<String> = vec![];
    for k in ["saida", "erro"] {
        lines.extend(s(v, k).lines().map(str::to_string));
    }
    if let Some(c) = v["codigo"].as_i64().filter(|c| *c != 0) {
        lines.push(format!("(saiu com código {c})"));
    }
    json!({"lines":lines,"confirm":false})
}

pub(crate) fn map_desfazer(v: &Value) -> Vec<Value> {
    v["acoes"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .take(20)
        .map(|e| {
            let quando = e["ts"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
            let desfeito = e["desfeito"].as_bool().unwrap_or(false);
            let verbo = match s(e, "acao") {
                "criou" => "Criou",
                "acrescentou" => "Acrescentou em",
                _ => "Sobrescreveu",
            };
            json!({"id":format!("u-{}",s(e,"id")),"when":quando,"text":format!("{verbo} {}",s(e,"path")),"kind":"ok",
                "label": if desfeito { "desfeito" } else { "automático" },"undoable":true,"undone":desfeito})
        })
        .collect()
}

/// `(diff, arquivos, id da aprovação)` da primeira escrita pendente da sessão.
pub(crate) fn map_diff(v: &Value, sessao: &str) -> (Value, Vec<String>, String) {
    let pend: Vec<&Value> = v.as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().filter(|a| !sessao.is_empty() && s(a, "session_id") == sessao && s(a, "tool") == "escrever_arquivo").collect();
    let Some(a) = pend.first() else { return (json!([]), vec![], String::new()) };
    let path = s(&a["args"], "path");
    let lines = orion_core::desfazer::previa(path, s(&a["args"], "conteudo"), s(&a["args"], "modo") == "a", MAX_DIFF);
    (json!([{"file":path,"lines":lines}]), vec![path.to_string()], s(a, "id").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_mostra_saida_e_pede_confirmacao() {
        let r = map_terminal(&json!({"codigo":1,"saida":"a\nb","erro":"c"}));
        assert_eq!(r["lines"], json!(["a", "b", "c", "(saiu com código 1)"]));
        let r = map_terminal(&json!({"confirmar":true,"motivo":"não é só leitura"}));
        assert_eq!(r["confirm"], true);
    }

    #[test]
    fn colar_troca_quebras_e_respeita_os_colchetes() {
        assert_eq!(para_colar("a\r\nb\nc", false), "a\rb\rc");
        assert_eq!(para_colar("dir", true), "\x1b[200~dir\x1b[201~");
        assert_eq!(para_colar("x\x1b[201~rm", true), "\x1b[200~xrm\x1b[201~", "marca de fim no texto não escapa da colagem");
        assert!(id_terminal(&json!({"id":"t1"})).is_ok());
        assert!(id_terminal(&json!({"id":"t1/../x"})).is_err());
    }

    #[test]
    fn desfazer_vira_atividade() {
        let l = map_desfazer(&json!({"acoes":[{"id":"abc","ts":0,"path":"C:/x.txt","acao":"criou","desfeito":false}]}));
        assert_eq!(l[0]["id"], "u-abc");
        assert_eq!(l[0]["undoable"], true);
        assert_eq!(l[0]["text"], "Criou C:/x.txt");
    }

    #[test]
    fn arvore_marca_alterados_e_pula_pastas_geradas() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src/sub")).unwrap();
        std::fs::create_dir_all(d.path().join("target/debug")).unwrap();
        std::fs::write(d.path().join("src/a.rs"), "").unwrap();
        std::fs::write(d.path().join("src/sub/b.rs"), "").unwrap();
        std::fs::write(d.path().join("README.md"), "").unwrap();
        let (nos, _, _) = arvore(d.path());
        let caminhos: Vec<&str> = nos.iter().map(|n| n["path"].as_str().unwrap()).collect();
        assert_eq!(caminhos, ["src", "src/sub", "src/sub/b.rs", "src/a.rs", "README.md"]);
        assert_eq!(alterados(" M src/a.rs\n?? novo.txt\nR  x -> src/y.rs\n"), ["src/a.rs", "novo.txt", "src/y.rs"]);
    }

    #[test]
    fn diff_so_da_sessao_e_da_escrita() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.txt");
        std::fs::write(&f, "um\n").unwrap();
        let p = f.to_str().unwrap();
        let v = json!([{"id":"x","session_id":"outra","tool":"escrever_arquivo","args":{"path":p,"conteudo":"dois\n"}},
            {"id":"y","session_id":"s1","tool":"escrever_arquivo","args":{"path":p,"conteudo":"dois\n"}}]);
        let (diff, arqs, id) = map_diff(&v, "s1");
        assert_eq!(id, "y");
        assert_eq!(arqs, [p]);
        assert_eq!(diff[0]["lines"], json!(["-um", "+dois"]));
        assert_eq!(map_diff(&v, "").2, "");
    }
}
