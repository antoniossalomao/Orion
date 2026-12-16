//! Pedidos da janela que faltavam atendente: desfazer, decidir o diff e terminal.
//!
//! - `desfazer {id}`: ids `u-…` são escritas do Orion com recibo (F04.13, `orion_core::desfazer`).
//! - `diff_decidir {id,allow,blocks?,base?}`: decide a aprovação pendente mostrada na aba Diff (a mesma de
//!   `aprovar`). Com `blocks` (F11.03), aceita só esses blocos da prévia de `base`; o núcleo recompõe o arquivo.
//! - Painel de contexto: árvore da pasta do projeto, alterados pelo `git status` e o branch.
//! - `terminal {cmd,confirmed}` → `{lines, confirm}`: roda pelo `/terminal/run` (comando seu; o que não é
//!   leitura provada volta pedindo confirmação, REGRAS.md: shell só roda sem confirmação o que é leitura provada).
use crate::janela::Janela;
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

impl Janela {
    pub(crate) async fn trabalho(&self, op: &str, arg: &Value) -> Option<Result<Value, String>> {
        Some(match op {
            "desfazer" => self.desfazer(s(arg, "id")).await,
            "diff_decidir" => {
                let id = s(arg, "id");
                if id.is_empty() {
                    Err("Nenhuma alteração pendente nesta conversa.".into())
                } else {
                    let allow = arg["allow"].as_bool().unwrap_or(false);
                    match arg["blocks"].as_array() {
                        Some(b) if allow => {
                            let blocos: Vec<usize> = b.iter().filter_map(Value::as_u64).map(|i| i as usize).collect();
                            self.aprovar_por_bloco(id, &blocos, s(arg, "base")).await.map(|_| Value::Null)
                        }
                        _ => self.aprovar(id, allow).await.map(|_| Value::Null),
                    }
                }
            }
            "terminal" => self.terminal(s(arg, "cmd"), arg["confirmed"].as_bool().unwrap_or(false)).await,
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

/// `(diff, arquivos, id da aprovação)` da primeira escrita pendente da sessão. O diff vem em blocos (F11.03):
/// `blocks` com as linhas de cada trecho, `base` (o arquivo que a prévia leu) e `partial` quando dá para aceitar por bloco.
pub(crate) fn map_diff(v: &Value, sessao: &str) -> (Value, Vec<String>, String) {
    let pend: Vec<&Value> = v.as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().filter(|a| !sessao.is_empty() && s(a, "session_id") == sessao && s(a, "tool") == "escrever_arquivo").collect();
    let Some(a) = pend.first() else { return (json!([]), vec![], String::new()) };
    let path = s(&a["args"], "path");
    let arquivo = match orion_core::blocos::previa(path, s(&a["args"], "conteudo"), s(&a["args"], "modo") == "a", orion_core::blocos::MAX_LINHAS) {
        Ok(p) => {
            let blocks: Vec<Value> = p.blocos.iter().map(|b| json!({"lines":b.linhas,"plus":b.mais,"minus":b.menos,"cut":b.cortado})).collect();
            let lines: Vec<&str> = p.blocos.iter().enumerate().flat_map(|(i, b)| (i > 0).then_some(" …").into_iter().chain(b.linhas.iter().map(String::as_str))).collect();
            json!({"file":path,"lines":lines,"blocks":blocks,"base":p.base,"partial":p.parcial_possivel()})
        }
        Err(e) => json!({"file":path,"lines":[format!(" ({e})")],"blocks":[],"base":"","partial":false}),
    };
    (json!([arquivo]), vec![path.to_string()], s(a, "id").to_string())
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
        assert_eq!(diff[0]["blocks"][0]["lines"], json!(["-um", "+dois"]));
        assert_eq!(diff[0]["partial"], false);
        assert_eq!(map_diff(&v, "").2, "");
    }
}
