//! Comandos de automação e MCP: `mcp-servidor`, `posso-desligar`, `downloads` e `rotina`.

use orion_core::config::{project_root, Settings};
use crate::context_tools;
use orion_core::{desligar, downloads, mcp_contexto, mcp_ponte, mcp_servidor, rotinas};
use orion_policy::PathGuard;
use orion_store::Store;
use std::io::BufRead;
use std::sync::Arc;

fn perguntar(p: &str) -> bool {
    eprint!("{p}");
    let mut s = String::new();
    let _ = std::io::stdin().lock().read_line(&mut s);
    s.trim().eq_ignore_ascii_case("s")
}

/// F28.08: o canal de ferramentas de tela do modo ao vivo. O agente da sessão abre este processo com o token
/// dela; o MCP vai linha a linha ao app pela ponte do canal, que confere o token. stdout é do protocolo.
pub fn ao_vivo_canal(s: &Settings) -> anyhow::Result<i32> {
    let token = std::env::var(orion_core::ao_vivo::canal::ENV_TOKEN).unwrap_or_default();
    if token.trim().is_empty() {
        eprintln!("orion ao-vivo-canal: aberto só pelo agente do modo ao vivo, com o token da sessão");
        return Ok(2);
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let endereco = orion_core::ao_vivo::canal::endereco(&s.data_dir);
    Ok(rt.block_on(mcp_ponte::servir_stdio(&endereco, token.trim(), None)))
}

/// O Orion como servidor MCP só de leitura (E7.7, F19.06). Em modo servidor, stdout é do protocolo: tudo o
/// que for mensagem humana sai em stderr.
///
/// Com credencial de ferramenta (`orion_client_`, de `conectar`), fala com o app aberto pela ponte local
/// e não precisa da senha do banco; sem o app, só abre o banco aqui se ele não for cifrado. Com o token
/// antigo (`omcp_`), lê o banco direto, como antes.
pub fn mcp_servidor(s: &Settings, token: bool, revogar: bool) -> anyhow::Result<i32> {
    if token || revogar {
        crate::cli_db::unlock_if_needed(s)?;
        let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
        if token {
            let t = mcp_servidor::gerar_token(&store)?;
            let e = mcp_servidor::ENV_TOKEN;
            println!(
                "Token gerado (aparece só agora; o anterior deixou de valer):\n\n  {t}\n\nClaude Code:\n  claude mcp add orion -e {e}={t} -- orion mcp-servidor\nCodex (~/.codex/config.toml):\n  [mcp_servers.orion]\n  command = \"orion\"\n  args = [\"mcp-servidor\"]\n  env = {{ {e} = \"{t}\" }}\n\nPara Claude Code, Cursor e Zed prefira `orion mcp-servidor conectar <ferramenta>`: credencial por ferramenta, com validade, no cofre do sistema."
            );
        } else {
            println!("{}", if mcp_servidor::revogar(&store)? { "token revogado" } else { "não havia token" });
        }
        return Ok(0);
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let credencial = mcp_contexto::token_do_ambiente();
    if let Some(t) = credencial.as_deref().filter(|t| t.starts_with(mcp_contexto::PREFIXO_CREDENCIAL)) {
        let db = s.db_path();
        let local = if !orion_core::dbopen::is_encrypted(&db) || orion_core::dbopen::is_unlocked() {
            match export_local(s) {
                Ok(e) => Some(e),
                Err(e) => {
                    eprintln!("orion mcp-servidor: sem leitura local ({e}); só pela ponte do app");
                    None
                }
            }
        } else {
            None
        };
        let endereco = mcp_ponte::endereco(&s.data_dir);
        return Ok(rt.block_on(mcp_ponte::servir_stdio(&endereco, t, local.as_ref().map(|e| e as &dyn orion_mcp::server::Handler))));
    }
    crate::cli_db::unlock_if_needed(s)?;
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    Ok(rt.block_on(mcp_servidor::servir(store, credencial, Some(s.effective_skills_dir()))))
}

/// O servidor de leitura neste processo, para quando o app está fechado e o banco não é cifrado. A
/// política vem das mesmas preferências do app (pastas bloqueadas valem aqui também) e grava o audit.
fn export_local(s: &Settings) -> anyhow::Result<orion_core::mcp_export::Export> {
    let mut s = s.clone();
    if let Ok(rp) = orion_core::runtime_preferences::RuntimePreferences::load(&s.data_dir, &s) {
        rp.apply(&mut s);
    }
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let ops = Arc::new(orion_store::ops::Operations::new(store.clone()));
    let policy = Arc::new(crate::estado::build_policy(&s, Some(ops)));
    orion_core::mcp_export::registrar_specs(&policy);
    let creds = Arc::new(orion_core::export_credentials::ExportCredentials::new(store.clone()));
    Ok(orion_core::mcp_export::Export { memory: store, policy, creds })
}

fn ferramenta_ou_erro(nome: &str) -> Option<mcp_contexto::Ferramenta> {
    let f = mcp_contexto::Ferramenta::ler(nome);
    if f.is_none() {
        eprintln!("ferramenta desconhecida: {nome} (use claude-code, cursor ou zed)");
    }
    f
}

/// Conecta uma ferramenta: credencial nova (a anterior dela deixa de valer), token no cofre do sistema e
/// a configuração impressa ou gravada no arquivo da ferramenta (F19.06).
pub fn mcp_conectar(s: &Settings, ferramenta: &str, projeto: Option<&str>, permissoes: Option<&str>, dias: i64, escrever: bool) -> anyhow::Result<i32> {
    let Some(f) = ferramenta_ou_erro(ferramenta) else { return Ok(2) };
    let perms = match mcp_contexto::permissoes(permissoes) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return Ok(2);
        }
    };
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let pid = match projeto {
        None => None,
        Some(p) => {
            let alvo = p.trim().to_lowercase();
            let achado = orion_core::projects::Projects::new(store.clone())
                .list(false)
                .map_err(|e| anyhow::anyhow!(e.0))?
                .into_iter()
                .find(|pr| [&pr["id"], &pr["name"]].iter().any(|x| x.as_str().is_some_and(|x| x.to_lowercase() == alvo)))
                .and_then(|pr| pr["id"].as_str().map(String::from));
            match achado {
                Some(id) => Some(id),
                None => {
                    eprintln!("projeto '{p}' não existe (ou está arquivado)");
                    return Ok(2);
                }
            }
        }
    };
    let creds = orion_core::export_credentials::ExportCredentials::new(store.clone());
    let c = match mcp_contexto::conectar(&creds, f, pid.as_deref(), &perms, dias) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("não conectei: {e}");
            return Ok(1);
        }
    };
    let no_cofre = context_tools::store_token(&c);
    let env = mcp_contexto::ambiente(f, (!no_cofre).then_some(c.token.as_str()));
    let exe = std::env::current_exe()?;
    let validade = chrono::DateTime::from_timestamp(c.expira_em as i64, 0).map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default();
    println!("{} conectado ao Orion, só leitura.", f.nome());
    println!("  Permissões: {}", c.permissoes.join(", "));
    println!("  Memória: {}", if pid.is_some() { "do projeto escolhido" } else { "pessoal" });
    println!("  Vale até: {validade} (conecte de novo para renovar)");
    if c.revogadas > 0 {
        println!("  A credencial anterior do {} deixou de valer.", f.nome());
    }
    if no_cofre {
        println!("  O token ficou no cofre do sistema ({}); a configuração leva só o nome da ferramenta.", f.segredo());
    } else {
        eprintln!("\nAviso: sem cofre do sistema, o token vai no ambiente da configuração. Não publique esse arquivo nem o ponha num repositório.");
    }
    println!("\nO Orion precisa estar aberto: a ferramenta conversa com ele por uma ponte local, sem a senha do banco.\n");
    match f {
        mcp_contexto::Ferramenta::ClaudeCode => {
            println!("Rode no terminal (escopo do usuário, fora de qualquer repositório):\n\n  {}", mcp_contexto::comando_claude(&exe, &env));
            println!("\nDepois confira com `claude mcp list` (o Orion aparece como \"orion\").");
        }
        _ => {
            let (home, config) = context_tools::user_dirs();
            let (Some(arquivo), Some(raiz), Some(trecho)) = (f.arquivo_config(&home, &config), f.chave_raiz(), mcp_contexto::trecho(f, &exe, &env)) else { return Ok(1) };
            if escrever {
                match mcp_contexto::mesclar_config(&arquivo, raiz, &mcp_contexto::entrada(&exe, &env)) {
                    Ok(copia) => {
                        println!("Gravei a entrada \"orion\" em {}.", arquivo.display());
                        if let Some(c) = copia {
                            println!("Cópia do arquivo anterior: {}", c.display());
                        }
                        println!("Reinicie o servidor MCP no {} (ou o próprio {}).", f.nome(), f.nome());
                        return Ok(0);
                    }
                    Err(e) => eprintln!("Não gravei: {e}\n"),
                }
            }
            println!("Cole em {} (dentro de \"{raiz}\", se ela já existir):\n\n{}", arquivo.display(), serde_json::to_string_pretty(&trecho)?);
            if !escrever {
                println!("\nOu rode de novo com --escrever para o Orion gravar (guarda uma cópia do arquivo antes).");
            }
        }
    }
    Ok(0)
}

/// Revoga a credencial da ferramenta, apaga o token do cofre e tira a entrada do arquivo dela.
pub fn mcp_desconectar(s: &Settings, ferramenta: &str) -> anyhow::Result<i32> {
    let Some(f) = ferramenta_ou_erro(ferramenta) else { return Ok(2) };
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let creds = orion_core::export_credentials::ExportCredentials::new(store);
    let n = mcp_contexto::desconectar(&creds, f).map_err(|e| anyhow::anyhow!(e))?;
    let _ = orion_ai::secrets::delete_secret(&f.segredo());
    println!("{}", if n > 0 { format!("{} desconectado: a credencial deixou de valer agora.", f.nome()) } else { format!("{} não estava conectado.", f.nome()) });
    match context_tools::remove_config(f) {
        Some(Ok(Some(arquivo))) => println!("Tirei a entrada \"orion\" de {} (cópia ao lado, .orion-bak).", arquivo.display()),
        Some(Ok(None)) => {}
        Some(Err(e)) => eprintln!("Não mexi na configuração: {e}. Tire a entrada \"orion\" à mão."),
        None => println!("No Claude Code, tire a entrada com: claude mcp remove --scope user orion"),
    }
    Ok(0)
}

/// As ferramentas conectadas, com validade e permissões (o token nunca aparece de novo).
pub fn mcp_clientes(s: &Settings) -> anyhow::Result<i32> {
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let agora = store.now();
    let creds = orion_core::export_credentials::ExportCredentials::new(store);
    let lista = mcp_contexto::conexoes(&creds).map_err(|e| anyhow::anyhow!(e))?;
    let ativas: Vec<_> = lista.iter().filter(|c| c["revoked"] == serde_json::json!(0) && c["expires_at"].as_f64().unwrap_or(0.0) > agora).collect();
    if ativas.is_empty() {
        println!("Nenhuma ferramenta conectada. Use: orion mcp-servidor conectar <claude-code|cursor|zed>");
        return Ok(0);
    }
    for c in ativas {
        let ate = chrono::DateTime::from_timestamp(c["expires_at"].as_f64().unwrap_or(0.0) as i64, 0).map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y").to_string()).unwrap_or_default();
        let perms: Vec<&str> = c["permissions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
        let nome = c["name"].as_str().unwrap_or("").trim_end_matches(" (servidor de contexto)");
        println!("- {nome}: {} · até {ate} · {}", perms.join(", "), if c["project_id"].is_null() { "memória pessoal" } else { "memória de projeto" });
    }
    Ok(0)
}

/// Preferências com a pasta de backup que o app usa: a do perfil do primeiro uso, depois a das
/// Configurações (`runtime-preferences`), como em `estado::montar` e `onboarding::start_backup`. Sem isso a
/// CLI olharia `ORION_BACKUP_DIR`/`dados/backups` enquanto o backup cifrado diário vai para outra pasta.
fn com_backup_do_app(s: &Settings) -> Settings {
    let mut s = s.clone();
    if let Some(p) = orion_core::onboarding::Profile::load(&s.data_dir).ok().flatten() {
        s.backup_dir = p.backup.clone().or_else(|| p.drive_backup.then(|| s.data_dir.join("backups")));
    }
    if let Ok(rp) = orion_core::runtime_preferences::RuntimePreferences::load(&s.data_dir, &s) {
        let mut t = s.clone();
        rp.apply(&mut t);
        s.backup_dir = t.backup_dir;
    }
    s
}

/// O que ficaria pela metade se o computador desligasse agora (só lê).
pub fn posso_desligar(s: &Settings) -> anyhow::Result<i32> {
    let store = orion_core::dbopen::open_store(&s.db_path())?;
    let rodando: Vec<serde_json::Value> = store
        .query("SELECT objective FROM background_tasks WHERE status IN ('rodando','pausada')", &[])?
        .iter()
        .map(|r| serde_json::json!({"status": "rodando", "objective": r["objective"]}))
        .collect();
    let r = desligar::posso_desligar(&s.repos, Some(&com_backup_do_app(s).effective_backup_dir()), &downloads::dirs_home().join("Downloads"), &rodando);
    println!("{}", desligar::texto(&r));
    Ok(if r["pode"] == serde_json::json!(true) { 0 } else { 1 })
}

fn guarda(s: &Settings) -> PathGuard {
    let safe = orion_policy::paths::trusted_roots(&s.repos, &s.extra_safe_roots);
    PathGuard { protected_roots: orion_core::config::raizes_protegidas(), safe_roots: safe, system_roots: orion_policy::paths::system_roots(), blocked_roots: s.blocked_roots.clone() }
}

/// Organizador de Downloads com regras suas (E9.4).
pub fn downloads(s: &Settings, acao: &str, simular: bool, hoje: bool, sim: bool) -> anyhow::Result<i32> {
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let d = downloads::Downloads::new(s.data_dir.join("regras_downloads.yaml"), store, guarda(s));
    match acao {
        "exemplo" => {
            if d.arquivo.exists() {
                println!("{} já existe; nada foi trocado", d.arquivo.display());
                return Ok(1);
            }
            if let Some(p) = d.arquivo.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::write(&d.arquivo, downloads::EXEMPLO)?;
            println!("exemplo gravado em {}\nleia e rode: orion downloads conceder", d.arquivo.display());
        }
        "estado" => {
            let e = d.estado();
            println!("{}: {}, {} regra(s)", e["arquivo"].as_str().unwrap_or(""), e["estado"].as_str().unwrap_or("").replace('_', " "), e["regras"]);
            if let Some(err) = e["erro"].as_str() {
                println!("ERRO: {err}");
            }
            for m in d.historico(10) {
                println!("  {}{} -> {}", if m["desfeito"] == serde_json::json!(true) { "(desfeito) " } else { "" }, m["de"].as_str().unwrap_or(""), m["para"].as_str().unwrap_or(""));
            }
        }
        "conceder" => {
            if !sim && !perguntar("As regras vão mover arquivos SEM perguntar. Conceder? [s/N] ") {
                println!("nada foi concedido");
                return Ok(1);
            }
            if let Err(e) = d.conceder() {
                eprintln!("{e}");
                return Ok(1);
            }
            println!("concedido (vale enquanto o arquivo de regras não mudar)");
        }
        "revogar" => println!("{}", if d.revogar() { "concessão revogada" } else { "não havia concessão" }),
        "desfazer" => match d.desfazer(if hoje { "hoje" } else { "ultimo" }) {
            Ok(r) => {
                println!("{} desfeito(s)", r["desfeitos"].as_array().map(Vec::len).unwrap_or(0));
                for p in r["pulados"].as_array().into_iter().flatten() {
                    println!("  pulado — {}", p.as_str().unwrap_or(""));
                }
            }
            Err(e) => {
                eprintln!("{e}");
                return Ok(1);
            }
        },
        _ => {
            let r = d.rodar(simular);
            println!("{}: {} {}, {} ficaram", r.status, r.movidos.len(), if simular { "a mover" } else { "movido(s)" }, r.ficaram);
            for m in &r.movidos {
                println!("  {} -> {}", m["de"].as_str().unwrap_or(""), m["para"].as_str().unwrap_or(""));
            }
            for x in &r.recusados {
                println!("  recusado — {x}");
            }
            return Ok(if r.status == "ok" { 0 } else { 1 });
        }
    }
    Ok(0)
}

/// Rotinas suas (E9.1): listar, exemplo, conceder, revogar.
pub fn rotina(s: &Settings, acao: &str, nome: Option<&str>, sim: bool) -> anyhow::Result<i32> {
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let pasta = s.data_dir.join("rotinas");
    let r = rotinas::RotinaStore::new(pasta.clone(), store);
    match acao {
        "exemplo" => {
            std::fs::create_dir_all(&pasta)?;
            let alvo = pasta.join("bom-dia.yaml");
            if alvo.exists() {
                println!("{} já existe; nada foi trocado", alvo.display());
                return Ok(1);
            }
            std::fs::write(&alvo, rotinas::EXEMPLO_BOM_DIA)?;
            println!("exemplo gravado em {}\nleia o arquivo e rode: orion rotina conceder bom-dia", alvo.display());
            return Ok(0);
        }
        "listar" => {
            let lista = r.listar();
            for c in &lista {
                let extra = c.erro.as_ref().map(|e| format!(" — ERRO: {e}")).unwrap_or_default();
                println!("{}: {}{extra}", c.nome, c.estado.replace('_', " "));
            }
            if lista.is_empty() {
                println!("nenhuma rotina em {} (orion rotina exemplo cria uma)", pasta.display());
            }
            return Ok(0);
        }
        _ => {}
    }
    let Some(nome) = nome else {
        eprintln!("faltou o nome da rotina");
        return Ok(1);
    };
    if acao == "conceder" {
        let Some((c, rot)) = r.obter(nome).and_then(|c| c.rotina.clone().map(|x| (c, x))) else {
            eprintln!("rotina '{nome}' não existe ou tem erro: {}", r.obter(nome).and_then(|c| c.erro).unwrap_or_default());
            return Ok(1);
        };
        println!("A rotina '{}' vai poder rodar SEM perguntar:", c.nome);
        for (i, p) in rot.passos.iter().enumerate() {
            let t = p.ferramenta.clone().or_else(|| p.falar.as_ref().map(|f| format!("falar: {f}"))).unwrap_or_else(|| "briefing".into());
            println!("  {}. {t}{}", i + 1, if p.argumentos.is_empty() { String::new() } else { format!(" {}", serde_json::Value::Object(p.argumentos.clone())) });
        }
        println!("liberar: {}. O resto pede aprovação.", if rot.liberar.is_empty() { "nada".to_string() } else { rot.liberar.join(", ") });
        if !sim && !perguntar("Conceder? [s/N] ") {
            println!("nada foi concedido");
            return Ok(1);
        }
        if let Err(e) = r.conceder(nome) {
            eprintln!("{e}");
            return Ok(1);
        }
        println!("concedida (vale enquanto o arquivo não mudar)");
        return Ok(0);
    }
    if acao == "revogar" {
        println!("{}", if r.revogar(nome) { "concessão revogada" } else { "não havia concessão" });
        return Ok(0);
    }
    eprintln!("para executar: com o Orion no ar, /rotina no Telegram, a frase no chat ou POST /rotinas/<nome>/executar");
    Ok(1)
}

/// Converte um arquivo no computador e guarda a cópia na biblioteca de resultados (E9.9).
pub fn converter(s: &Settings, arquivo: &str, formato: &str, saida: Option<&str>) -> anyhow::Result<i32> {
    use orion_core::conversor::{converter_guardar_detalhado, formatos_para};
    let origem = std::path::PathBuf::from(arquivo);
    if formato == "?" {
        let lista = formatos_para(&origem.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default());
        println!("{}", if lista.is_empty() { "não sei converter esse tipo de arquivo".to_string() } else { lista.join(", ") });
        return Ok(if lista.is_empty() { 1 } else { 0 });
    }
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let destino = saida.map(std::path::PathBuf::from).unwrap_or_else(|| s.data_dir.join("conversoes"));
    let lib = orion_core::resultados::Library::new(store, s.data_dir.join("resultados"));
    match converter_guardar_detalhado(&origem, formato, &destino, Some(&lib)) {
        Ok((c, item)) => {
            println!("pronto: {}", c.arquivo.display());
            if let Some(aviso) = c.aviso {
                println!("{aviso}");
            }
            if let Some(i) = item {
                println!("cópia na biblioteca de resultados (id {})", i["id"]);
            }
            Ok(0)
        }
        Err(e) => {
            eprintln!("não converteu: {e}");
            Ok(1)
        }
    }
}

/// Skill `estilo-antonio` a partir dos seus repositórios (E7.8). Nasce desativada.
pub fn estilo(s: &Settings, repos: &[String], agente: &str, ativar: bool, sim: bool) -> anyhow::Result<i32> {
    use orion_core::estilo;
    let pasta = s.effective_skills_dir();
    if ativar {
        return Ok(match estilo::ativar(&pasta) {
            Ok(p) => {
                println!("skill ativada: {}", p.display());
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    if repos.is_empty() {
        eprintln!("informe as pastas dos repositórios (ou --ativar)");
        return Ok(1);
    }
    if !sim && !perguntar(&format!("O código de {} repositório(s) será LIDO pela CLI da sua assinatura ({agente}) e o resumo volta para uma skill. Continuar? [s/N] ", repos.len())) {
        println!("nada foi enviado");
        return Ok(1);
    }
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    // o código sai do computador (REGRAS.md: toda saída de dado fica registrada, sem conteúdo)
    orion_ai::saidas::definir_destino(Some(orion_ai::saidas::destino_store(store.clone())));
    let d = orion_ai::delegate::Delegator::new(store, orion_ai::delegate::default_agents(), 600.0, 20_000);
    let r = estilo::gerar(&repos.iter().map(std::path::PathBuf::from).collect::<Vec<_>>(), &d, &pasta, Some(agente));
    orion_ai::saidas::definir_destino(None);
    match r {
        Ok(a) => {
            println!("skill pendente gravada em {}\nleia e rode: orion estilo --ativar", a.display());
            Ok(0)
        }
        Err(e) => {
            eprintln!("{e}");
            Ok(1)
        }
    }
}

/// Confere instalação, banco, login, chaves, MCP e backup (sem rede).
pub fn doctor(s: &Settings) -> anyhow::Result<i32> {
    let (txt, cod) = orion_core::doctor::relatorio(&orion_core::doctor::checar(&com_backup_do_app(s)));
    println!("{txt}");
    Ok(cod)
}

/// Gera o arquivo de início automático do sistema (não ativa sozinho).
pub fn autostart(s: &Settings, plataforma: Option<&str>, install: bool, dir: Option<&str>, force: bool, ponte: bool) -> anyhow::Result<i32> {
    use orion_core::autostart::*;
    let exe = std::env::current_exe()?;
    let home = orion_core::downloads::dirs_home();
    let a = match render(plataforma.unwrap_or_else(|| detectar()), &exe, &project_root(), &s.data_dir.join("logs"), &home, ponte) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return Ok(1);
        }
    };
    if !(install || dir.is_some()) {
        println!("# {}\n{}", a.arquivo.display(), a.conteudo);
    } else {
        match instalar(&a, dir.map(std::path::Path::new), force) {
            Ok(alvo) => {
                if a.plataforma == "macos" {
                    std::fs::create_dir_all(s.data_dir.join("logs"))?;
                }
                println!("gravado: {}", alvo.display());
            }
            Err(e) => {
                eprintln!("{e}");
                return Ok(1);
            }
        }
    }
    println!("para ligar: {}\npara desligar: {}", a.ativar, a.desativar);
    Ok(0)
}

/// Sobe os servidores do mcp.json e mostra o estado de cada um com suas ferramentas.
pub fn mcp_check(s: &Settings, config: Option<&str>) -> anyhow::Result<i32> {
    use orion_core::mcp_client::{describe, manager_from_file};
    let caminho = config.map(std::path::PathBuf::from).unwrap_or_else(|| s.effective_mcp_config());
    let g = match manager_from_file(&caminho, vec![]) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{e}");
            return Ok(1);
        }
    };
    let Some(g) = g else {
        println!("nenhum servidor habilitado em {}", caminho.display());
        return Ok(0);
    };
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    rt.block_on(async {
        g.start().await;
        println!("{}", describe(&g).join("\n"));
        let ok = g.status().values().all(|v| v.starts_with("ok"));
        g.stop().await;
        Ok(if ok { 0 } else { 1 })
    })
}

/// Importa o export do SurrealDB do legado.
pub fn import_surreal(s: &Settings, pasta: &str, assistente: &[String]) -> anyhow::Result<i32> {
    let store = orion_core::dbopen::open_store(&s.db_path())?;
    let mut nomes = vec!["Orion".to_string()];
    nomes.extend(assistente.iter().cloned());
    match orion_core::importer::import_surreal_export(&store, std::path::Path::new(pasta), &nomes) {
        Ok(r) => {
            println!("{}", r.resumo());
            Ok(0)
        }
        Err(e) => {
            eprintln!("{e}");
            Ok(1)
        }
    }
}

/// Fase 0: confere o export do legado (contagens, ensaio de importação e restauração).
pub fn verify_export(pasta: &str, assistente: &[String], env: Option<&str>, google_auth: Option<&str>, vault: Option<&str>, sem_ensaio: bool) -> anyhow::Result<i32> {
    let mut nomes = vec!["Orion".to_string()];
    nomes.extend(assistente.iter().cloned());
    let p = |x: Option<&str>| x.map(std::path::PathBuf::from);
    let (env, ga, v) = (p(env), p(google_auth), p(vault));
    let rel = orion_core::migration::verify_export(std::path::Path::new(pasta), &nomes, env.as_deref(), ga.as_deref(), v.as_deref(), !sem_ensaio);
    println!("{}", rel.linhas().join("\n"));
    Ok(if rel.ok() { 0 } else { 1 })
}

/// Transcreve áudio ou vídeo para uma nota no 00 Inbox (o áudio vai ao provedor).
pub fn transcrever(s: &Settings, alvo: &str, titulo: &str, sim: bool, propor: bool) -> anyhow::Result<i32> {
    use orion_core::capture::Capturer;
    use orion_core::media_transcribe::*;
    let Some(tr) = crate::estado::transcriber_from_settings(s) else {
        eprintln!("sem ORION_TRANSCRIBE_API_KEY: não há provedor de transcrição");
        return Ok(1);
    };
    let Some(vault) = &s.vault_dir else {
        eprintln!("defina ORION_VAULT_DIR: a nota vai para o 00 Inbox do vault");
        return Ok(1);
    };
    let e_link = alvo.to_lowercase().starts_with("http://") || alvo.to_lowercase().starts_with("https://");
    let origem = if e_link { "baixado do link".to_string() } else { format!("de '{}'", std::path::Path::new(alvo).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()) };
    if !sim && !perguntar(&format!("O áudio {origem} será ENVIADO ao provedor de transcrição ({}). Continuar? [s/N] ", s.transcribe_url)) {
        println!("nada foi enviado");
        return Ok(1);
    }
    let cap = Capturer::new(vault.clone(), &s.capture_folder);
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    // o áudio sai do computador (REGRAS.md: toda saída de dado fica registrada, sem conteúdo)
    orion_ai::saidas::definir_destino(Some(orion_ai::saidas::destino_store(store.clone())));
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let progresso = |i: usize, n: usize| println!("transcrevendo parte {i}/{n}…");
    let r = rt.block_on(async {
        if e_link {
            println!("baixando o áudio…");
            transcrever_link(alvo, &tr, &cap, titulo, &progresso).await
        } else {
            transcrever_arquivo(std::path::Path::new(alvo), &tr, &cap, titulo, &progresso).await
        }
    });
    orion_ai::saidas::definir_destino(None);
    let nota = match r {
        Ok(n) => n,
        Err(e) => {
            eprintln!("{e}");
            return Ok(1);
        }
    };
    println!("nota criada: {}", nota.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    if propor {
        return propor_da_nota(s, &nota, sim, store, &rt);
    }
    Ok(0)
}

/// E9.11: o texto transcrito vai ao modelo, que propõe tarefas, lembretes e fatos. Cada item vira
/// um aviso na caixa de atividade para aprovar ou descartar; nada é criado aqui.
fn propor_da_nota(s: &Settings, nota: &std::path::Path, sim: bool, store: Arc<Store>, rt: &tokio::runtime::Runtime) -> anyhow::Result<i32> {
    let Some(gw) = crate::estado::gateway_from_settings(s) else {
        eprintln!("sem modelo configurado: a nota ficou, mas não há propostas");
        return Ok(0);
    };
    if !sim && !perguntar("O TEXTO transcrito será enviado ao modelo de chat para extrair tarefas. Continuar? [s/N] ") {
        println!("nenhuma proposta foi pedida");
        return Ok(0);
    }
    let m = orion_core::modos::Modos::new(store.clone(), "", None);
    crate::estado::cortar_nuvem_no_panico(&gw, move || m.panico());
    orion_ai::saidas::definir_destino(Some(orion_ai::saidas::destino_store(store.clone())));
    let texto = String::from_utf8_lossy(&std::fs::read(nota)?).into_owned();
    let itens = rt.block_on(orion_core::propostas::extrair(&gw, &texto));
    orion_ai::saidas::definir_destino(None);
    let itens = match itens {
        Ok(i) => i,
        Err(e) => {
            eprintln!("o modelo não respondeu: {e}");
            return Ok(1);
        }
    };
    let ops = Arc::new(orion_store::ops::Operations::new(store.clone()));
    let ids = orion_core::propostas::Propostas::new(store, ops).guardar(&nota.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), &itens)?;
    println!("{} proposta(s) na caixa de atividade (Atividade → Aprovar ou Descartar)", ids.len());
    Ok(0)
}

/// `orion plugin ...`: plugins locais (a concessão vale pelo hash do pacote inteiro).
pub fn plugin(s: &Settings, acao: &str, alvo: Option<&str>) -> i32 {
    use orion_core::plugins_locais::{describe, PluginStore};
    let loja = PluginStore::new(s.effective_plugins_dir());
    if acao == "listar" {
        let todos = loja.lista();
        for p in &todos {
            let d = describe(p);
            println!("{} {} [{}] — {}", d["nome"].as_str().unwrap_or(""), d["versao"].as_str().unwrap_or(""), d["estado"].as_str().unwrap_or(""), d["descricao"].as_str().unwrap_or(""));
            println!("   skills: {}", d["skills"]);
            for sv in d["servidores"].as_array().into_iter().flatten() {
                println!("   MCP {}: {} → {} (risco padrão {})", sv["nome"].as_str().unwrap_or(""), sv["transporte"].as_str().unwrap_or(""), sv["executa"].as_str().unwrap_or(""), sv["risco_padrao"].as_str().unwrap_or(""));
            }
        }
        if todos.is_empty() {
            println!("nenhum plugin em {}", loja.raiz.display());
        }
        return 0;
    }
    let Some(alvo) = alvo else {
        eprintln!("faltou a pasta ou o nome do plugin");
        return 1;
    };
    let r: Result<(), orion_core::plugins_locais::PluginError> = (|| {
        match acao {
            "instalar" | "atualizar" => {
                let p = loja.instalar(std::path::Path::new(alvo), acao == "atualizar")?;
                let d = describe(&p);
                println!("{} {} instalado, SEM concessão. Isto é o que ele liberaria:", p.nome, p.versao);
                println!("   skills: {}", d["skills"]);
                for sv in d["servidores"].as_array().into_iter().flatten() {
                    println!("   MCP {}: {} → {}", sv["nome"].as_str().unwrap_or(""), sv["transporte"].as_str().unwrap_or(""), sv["executa"].as_str().unwrap_or(""));
                    let livres = sv["ferramentas"].as_object().filter(|o| !o.is_empty()).map(|o| serde_json::Value::Object(o.clone()).to_string()).unwrap_or_else(|| format!("(todas com risco {})", sv["risco_padrao"].as_str().unwrap_or("")));
                    println!("      ferramentas: {livres}");
                }
                println!("Para liberar: orion plugin conceder {} (vale depois de reiniciar o Orion)", p.nome);
            }
            "conceder" => {
                loja.conceder(alvo)?;
                println!("{alvo}: concedido; reinicie o Orion para valer");
            }
            "revogar" => println!("{}", if loja.revogar(alvo)? { "revogado; reinicie o Orion" } else { "esse plugin não tinha concessão" }),
            _ => println!("{}", if loja.remover(alvo)? { "removido" } else { "plugin não encontrado" }),
        }
        Ok(())
    })();
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// `orion ponte --parear`: cria o token da ponte (escopo `ponte`, só o hash vai para o `auth.db`) e o
/// guarda no cofre do sistema. Parear de novo desfaz o pareamento anterior. Rodar a ponte em si
/// (teclas globais, bandeja, captura de tela) é o cliente de desktop.
pub fn ponte(s: &Settings, parear: bool) -> i32 {
    const SEGREDO: &str = "ORION_PONTE_TOKEN";
    if !parear {
        eprintln!("a ponte de desktop (teclas globais, bandeja e captura) é o cliente de desktop; aqui só há `orion ponte --parear`");
        return 1;
    }
    let auth = match orion_core::auth::AuthService::open(&s.auth_db_path(), &s.auth_user, s.session_ttl_h as f64 * 3600.0) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("não abri o banco de login: {e}");
            return 1;
        }
    };
    let host = std::fs::read_to_string("/etc/hostname").map(|h| h.trim().to_string()).ok().or_else(|| std::env::var("COMPUTERNAME").ok()).unwrap_or_else(|| "ponte".into());
    let token = match auth.create_device_token("ponte", &host) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("não consegui criar o token: {e}");
            return 1;
        }
    };
    match orion_ai::secrets::set_secret(SEGREDO, &token) {
        Ok(()) => {
            println!("ponte pareada: o token ficou no cofre do sistema como {SEGREDO} (escopo 'ponte').");
            0
        }
        Err(e) => {
            eprintln!("cofre indisponível ({e}): defina {SEGREDO} no ambiente da ponte com este valor (aparece só agora):\n{token}");
            1
        }
    }
}

/// Confirma (ou desfaz) que a tela pode ser bloqueada ao sair
/// (REGRAS.md: presença só pausa e retoma, cumpre e bloqueia só com sua confirmação).
pub fn presenca(s: &Settings, acao: &str) -> anyhow::Result<i32> {
    use orion_core::vigia::CHAVE_BLOQUEIO;
    let store = orion_core::dbopen::open_store(&s.db_path())?;
    match acao {
        "confirmar" => {
            store.counter_set(CHAVE_BLOQUEIO, 1)?;
            let aviso = if s.presence_lock { "" } else { " (ligue ORION_PRESENCE_LOCK=true)" };
            println!("bloqueio ao sair confirmado{aviso}");
        }
        "desfazer" => {
            store.counter_set(CHAVE_BLOQUEIO, 0)?;
            println!("bloqueio ao sair desfeito");
        }
        _ => {
            let confirmado = store.counter_get(CHAVE_BLOQUEIO) == 1;
            println!(
                "presença {}: bloqueio ao sair {} e {}",
                if s.presence_enabled { "ligada" } else { "desligada (ORION_PRESENCE_ENABLED)" },
                if s.presence_lock { "pedido" } else { "desligado (ORION_PRESENCE_LOCK)" },
                if confirmado { "confirmado" } else { "não confirmado (`orion presenca confirmar`)" },
            );
        }
    }
    Ok(0)
}

/// Cadastro e apagar do próprio rosto (E11.5; REGRAS.md: rosto é local, cadastrado só pelo dono,
/// e nunca sai do computador). Nenhuma ferramenta do modelo.
pub fn rosto(s: &Settings, acao: &str, nome: &str, fotos: usize) -> anyhow::Result<i32> {
    use orion_core::rosto::{CofreSistema, Rostos, LIMIAR};
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let rostos = Rostos::new(store, s.face_model.clone(), LIMIAR, None).com_cofre(Arc::new(CofreSistema));
    match acao {
        "apagar" => {
            println!("rosto apagado: {} vetor(es)", rostos.apagar(nome));
            Ok(0)
        }
        "estado" => {
            println!(
                "cadastrado({nome}): {}, modelo: {}, câmera: {}",
                rostos.cadastrado(nome),
                if rostos.disponivel() { "ok" } else { "indisponível" },
                if s.camera { "ligada" } else { "desligada (ORION_CAMERA)" },
            );
            Ok(0)
        }
        _ => {
            if !s.camera {
                eprintln!("defina ORION_CAMERA=true para capturar fotos do rosto");
                return Ok(1);
            }
            if !rostos.disponivel() {
                eprintln!("reconhecimento facial indisponível");
                return Ok(1);
            }
            let n = fotos.clamp(orion_core::rosto::MIN_AMOSTRAS, 10);
            println!("olhe para a câmera: {n} fotos, uma por segundo");
            let mut amostras = Vec::with_capacity(n);
            for _ in 0..n {
                match orion_core::camera::foto_jpeg(s.camera_device as i32, 10.0) {
                    Ok(jpeg) => amostras.push(jpeg),
                    Err(e) => {
                        eprintln!("{e}");
                        return Ok(1);
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            match rostos.cadastrar(&amostras, nome) {
                Ok(total) => {
                    println!("cadastrado: {total} amostra(s)");
                    Ok(0)
                }
                Err(e) => {
                    eprintln!("{e}");
                    Ok(1)
                }
            }
        }
    }
}

/// Legenda ao vivo (E11.7): abre a URL da legenda no navegador ou imprime por N segundos.
pub fn legenda(s: &Settings, segundos: u64) -> anyhow::Result<i32> {
    let modelo = s.subtitle_model.as_ref().or(s.local_stt_model.as_ref());
    if !s.subtitles || modelo.is_none() {
        eprintln!("legenda desligada: ligue em Configurações › Voz e câmera (ou ORION_SUBTITLES=true) e tenha um modelo Whisper (ORION_SUBTITLE_MODEL ou ORION_LOCAL_STT_MODEL)");
        return Ok(1);
    }
    if segundos == 0 {
        eprintln!("a legenda aparece sobre a tela com o app aberto; no terminal use `orion legenda <segundos>`");
        return Ok(1);
    }
    let Some(modelo) = modelo else { return Ok(1) };
    let tr = match orion_core::legenda::criar_transcritor(&modelo.to_string_lossy(), s.subtitle_translate) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return Ok(1);
        }
    };
    let leg = Arc::new(orion_core::legenda::Legenda::new(tr, 200.0));
    let parar = orion_core::legenda::iniciar_thread(leg.clone(), &s.subtitle_device);
    let inicio = std::time::Instant::now();
    let mut vistas = 0usize;
    while inicio.elapsed().as_secs() < segundos {
        let est = leg.estado();
        let linhas = est["linhas"].as_array().cloned().unwrap_or_default();
        if linhas.len() > vistas {
            for l in &linhas[vistas..] {
                println!("[{}] {}", l["hora"].as_str().unwrap_or(""), l["texto"].as_str().unwrap_or(""));
            }
            vistas = linhas.len();
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    parar();
    Ok(0)
}

/// Diagnóstico da escuta: lista dispositivos ou informa estado (sem agente, sem rede, sem gravar).
pub fn wake_test(#[allow(unused_variables)] s: &Settings, listar: bool, segundos: u64) -> anyhow::Result<i32> {
    if listar {
        let devs = orion_core::wake::listar_microfones();
        if devs.is_empty() {
            println!("nenhum microfone listado (instale ffmpeg ou pactl/arecord)");
        } else {
            for (idx, nome) in devs {
                println!("[{idx}] {nome}");
            }
        }
        return Ok(0);
    }
    #[cfg(windows)]
    {
        let model = s.wake_model.as_ref().ok_or_else(|| anyhow::anyhow!("Defina ORION_WAKE_MODEL para o orion.onnx candidato ou validado"))?;
        let mut detector = orion_voice::OrionWake::load_for_calibration(model)?;
        let microphone = orion_voice::Microphone::open(&s.wake_device)?;
        let start = std::time::Instant::now();
        let duration = std::time::Duration::from_secs(segundos.clamp(1, 600));
        let mut activations = 0;
        println!("Teste local de Orion: sem transcrição, agente, gravação ou rede.");
        while start.elapsed() < duration {
            if let Some(frame) = microphone.read_frame() {
                if detector.feed(&frame) { activations += 1; println!("ativação {activations}"); }
            } else { anyhow::bail!("microfone desconectado"); }
        }
        println!("Ativações: {activations}");
        Ok(0)
    }
    #[cfg(not(windows))]
    anyhow::bail!("calibração nativa disponível no Windows (tempo solicitado: {segundos}s)")
}


/// Bundle da palavra: `ORION_WAKE_MODEL` quando aponta para um `orion.onnx`, senão a pasta que a
/// instalação usa (`modelos/orion-wake`).
pub fn bundle_da_palavra(s: &Settings) -> std::path::PathBuf {
    s.wake_model
        .clone()
        .filter(|m| m.file_name().is_some_and(|n| n == "orion.onnx"))
        .unwrap_or_else(|| s.data_dir.join("modelos").join("orion-wake").join("orion.onnx"))
}

/// Homologa a palavra "Orion" no microfone e na sala do usuário (F15.06). Mede a mesma cascata da
/// escuta: nada é gravado nem enviado, só a contagem vai para o `orion.json` do bundle.
pub fn wake_homologar(#[allow(unused_variables)] s: &Settings, fase: &str, tentativas: usize, horas: f64) -> anyhow::Result<i32> {
    anyhow::ensure!(["tudo", "positivos", "negativos"].contains(&fase), "--fase: tudo, positivos ou negativos");
    anyhow::ensure!((10..=500).contains(&tentativas), "--tentativas entre 10 e 500");
    anyhow::ensure!(horas.is_finite() && (0.05..=24.0).contains(&horas), "--horas entre 0,05 e 24");
    #[cfg(windows)]
    {
        use orion_core::wake_homologacao::{medir_negativos, medir_positivos, Evento};
        use orion_local::wake::{record_homologation, HomologationPhase};
        let model = bundle_da_palavra(s);
        let dir = model.parent().ok_or_else(|| anyhow::anyhow!("pasta do modelo ausente"))?.to_path_buf();
        let acustico = orion_core::native_audio::OpenWakeWord::for_homologation(&model).map_err(|e| anyhow::anyhow!("{e} ({})", model.display()))?;
        let vad = crate::estado::discover_model(s, "vad").and_then(|m| orion_core::vad_silero::Silero::load(&m).ok()).map(|v| Box::new(v) as Box<dyn orion_core::wake::SpeechVad>);
        let mut detector = crate::estado::cascata_orion(s, Box::new(acustico), vad);
        let pipeline = detector.pipeline();
        let mut mic = orion_core::native_audio::CpalSource::open(&s.wake_device).map_err(|e| anyhow::anyhow!(e))?;
        let parar = std::sync::atomic::AtomicBool::new(false);
        let hoje = chrono::Local::now().format("%Y-%m-%d").to_string();
        println!("Homologação da palavra Orion ({pipeline}). Nada é gravado nem enviado; só a contagem fica no orion.json.");
        if fase != "negativos" {
            println!("\nParte 1: diga \"Orion\" quando eu pedir, uma vez por pedido, e espere o próximo.");
            let r = medir_positivos(&mut detector, &mut mic, tentativas, 4.0, 2.5, &parar, &mut |e| match e {
                Evento::Pedir { n, total, jeito } => println!("({n}/{total}) Diga \"Orion\" agora, {jeito}."),
                Evento::Resultado { acertou, .. } => println!("   {}", if acertou { "ouvi" } else { "não ouvi" }),
                _ => {}
            })
            .map_err(|e| anyhow::anyhow!(e))?;
            println!("Acertos: {} de {} ({:.1}%)", r.acertos, r.tentativas, 100.0 * r.acertos as f64 / r.tentativas.max(1) as f64);
            record_homologation(&dir, HomologationPhase::Positives(r.tentativas, r.acertos), &pipeline, &hoje)?;
        }
        if fase != "positivos" {
            println!("\nParte 2: deixe o Orion escutando por {horas:.1} h com o dia normal em volta (TV, música, conversa). Não diga \"Orion\".");
            let r = medir_negativos(&mut detector, &mut mic, horas * 3600.0, &parar, &mut |e| match e {
                Evento::FalsoAlarme { segundos, total } => println!("   falso alarme {total} aos {:.0} min", segundos / 60.0),
                Evento::Progresso { segundos } if (segundos as u64) % 600 < 60 => println!("   {:.0} min", segundos / 60.0),
                _ => {}
            })
            .map_err(|e| anyhow::anyhow!(e))?;
            println!("Falsos alarmes: {} em {:.2} h ({:.2} por hora)", r.ativacoes, r.segundos / 3600.0, r.por_hora());
            record_homologation(&dir, HomologationPhase::Negatives(r.ativacoes, r.segundos), &pipeline, &hoje)?;
        }
        let manifest = orion_local::wake::load(&dir, true)?.1;
        match (&manifest.metrics, manifest.status.as_str()) {
            (Some(_), "validated") => println!("\nHomologado. Ligue o motor openwakeword (ORION_WAKE_ENGINE=openwakeword) para usar o modelo novo."),
            (Some(m), _) => println!("\nAinda não passou: {:.1}% de acerto (meta 95%) e {:.2} falso/h (meta 0,5). O motor Whisper continua.", m.recall * 100.0, m.false_alarms_per_hour),
            (None, _) => println!("\nFalta a outra parte (rode com --fase {}).", if fase == "positivos" { "negativos" } else { "positivos" }),
        }
        Ok(0)
    }
    #[cfg(not(windows))]
    anyhow::bail!("homologação nativa disponível no Windows ({tentativas} tentativas, {horas} h)")
}

/// Arquivo evolutivo do prompt de consolidação: só propõe, nunca troca o prompt em uso. Os casos
/// são sintéticos e fixos; o texto deles vai ao modelo configurado (pode ser nuvem), por isso pergunta.
pub fn evolve_prompt(s: &Settings, rounds: usize, sim: bool) -> anyhow::Result<i32> {
    let Some(gw) = crate::estado::gateway_from_settings(s) else {
        eprintln!("sem modelo configurado");
        return Ok(1);
    };
    if !sim && !perguntar("Os casos de teste (sintéticos) serão enviados ao modelo configurado. Continuar? [s/N] ") {
        println!("nada foi enviado");
        return Ok(1);
    }
    let panico = crate::estado::panico_no_banco(s);
    crate::estado::cortar_nuvem_no_panico(&gw, move || panico);
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let archive = rt.block_on(orion_core::memory::evolve::evolve(&gw, None, rounds));
    println!("{}", orion_core::memory::evolve::report(&archive));
    Ok(0)
}

/// `orion inteligencia`: a automelhoria de inteligência pela linha de comando (F26.05, ADR 0012).
/// Usa o mesmo banco e o mesmo reranker do app; nada vai a modelo nem à rede.
pub fn inteligencia(s: &Settings, acao: &str, versao: u32) -> anyhow::Result<i32> {
    let memory = std::sync::Arc::new(crate::estado::memory_from_settings(s)?);
    let a = orion_core::learning::Learner::new(memory);
    a.carregar();
    let linha = |n: &orion_core::learning::Notas| {
        let f = |v: Option<f64>| v.map(|x| format!("{:.1}", x * 100.0)).unwrap_or_else(|| "-".into());
        format!("geral {:.1} · rota {} · memória {} · {}/{} casos com acerto", n.geral * 100.0, f(n.rota), f(n.memoria), n.acertos, n.casos)
    };
    match acao {
        "medir" => {
            let (n, fixos, aprendidos) = a.medir();
            println!("Versão em uso: {}", a.historico().ativa);
            println!("Casos: {fixos} fixos, {aprendidos} aprendidos com o uso");
            println!("{}", linha(&n));
        }
        "rodar" => {
            let Some(r) = a.rodar("manual") else {
                eprintln!("outra rodada em andamento");
                return Ok(1);
            };
            println!("Casos: {} fixos, {} aprendidos com o uso", r.casos_fixos, r.casos_aprendidos);
            println!("Antes:  {}", linha(&r.antes));
            if let Some(c) = &r.candidato {
                println!("Depois: {}", linha(c));
            }
            match r.aplicada {
                Some(n) => println!("Aplicado como versão {n}: {}", r.motivo),
                None => println!("Nada mudou: {}", r.motivo),
            }
            for p in orion_core::learning::propostas(&r) {
                println!("Proposta ({}): {}. {}", p.categoria, p.titulo, p.detalhe);
            }
        }
        "historico" => {
            let h = a.historico();
            println!("Versão em uso: {}", h.ativa);
            for v in &h.versoes {
                println!("v{} · {} · {}", v.numero, v.origem, if v.mudancas.is_empty() { "sem mudança".to_string() } else { v.mudancas.join("; ") });
            }
            for r in &h.rodadas {
                println!("rodada {} · {} · {}", r.origem, linha(&r.antes), r.motivo);
            }
        }
        _ => {
            let v = a.voltar(versao).map_err(|e| anyhow::anyhow!(e))?;
            println!("Em uso: versão {} ({})", v.numero, v.nota);
        }
    }
    Ok(0)
}
