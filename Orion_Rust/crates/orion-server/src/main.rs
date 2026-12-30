//! `orion`: abre o app (padrão) e traz os comandos de manutenção.
//!
//! No Windows o executável é de janela (sem console piscando ao abrir o app); a CLI anexa o console de
//! quem a chamou, a menos que a saída já esteja redirecionada (pipe ou arquivo).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod appmode;
mod file_tree;
mod janela;
mod janela_avisos;
mod janela_anexos;
mod janela_extras;
mod janela_github;
mod janela_vida;
mod janela_web;
mod janela_comandos;
mod janela_trabalho;
mod janela_isso;
mod janela_canvas;
mod janela_camera;
mod janela_voz;
mod janela_uso;
mod janela_ao_vivo;
mod janela_cfg;
mod janela_plugins;
mod context_tools;
mod janela_navegador;
mod ilha;
mod sobreposicoes;
mod segundo_plano;
mod camera_module;
mod native_resources;
mod diary;
mod resumos;
mod vault_auditoria;
mod vault_sync;
mod ponte_navegador;
mod ponte_casa;
mod janela_casa;
mod onboarding;
mod onboarding_drive;
mod onboarding_hello;
mod onboarding_imports;
mod cli_db;
mod cli_extra;
mod estado;
mod embedded;
mod http;
mod log;
mod rotas;

use clap::{Parser, Subcommand};
use orion_core::config::Settings;
use orion_core::modos::Modos;
use orion_store::ops::Operations;
use orion_store::Store;
use std::io::BufRead;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "orion", version, about = "Orion — assistente pessoal")]
struct Cli {
    /// Abre escondido na bandeja (é o que o início com o Windows usa).
    #[arg(long, global = true)]
    background: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

/// Credenciais de ferramentas externas para o servidor de contexto (F19.06).
#[derive(Subcommand)]
enum AcaoMcp {
    /// Cria a credencial da ferramenta (claude-code, cursor ou zed) e mostra ou grava a configuração.
    Conectar {
        ferramenta: String,
        /// Id ou nome do projeto; sem ele, a memória pessoal.
        #[arg(long)]
        projeto: Option<String>,
        /// search, facts, sources, artifacts (separadas por vírgula) ou "todas". Padrão: search,facts.
        #[arg(long)]
        permissoes: Option<String>,
        /// Validade em dias (1 a 30).
        #[arg(long, default_value_t = orion_core::mcp_contexto::DIAS_PADRAO)]
        dias: i64,
        /// Grava a entrada no arquivo da ferramenta (Cursor e Zed), com cópia do original.
        #[arg(long)]
        escrever: bool,
    },
    /// Revoga a credencial da ferramenta e tira a entrada do arquivo dela.
    Desconectar { ferramenta: String },
    /// Lista as ferramentas conectadas, com validade e permissões.
    Clientes,
}

#[derive(Subcommand)]
enum Cmd {
    /// Confere a inferência embarcada com um modelo GGUF já instalado, sem rede.
    #[command(name = "local-test")]
    LocalTest {
        #[arg(long)]
        model: PathBuf,
        #[arg(long)]
        gpu: bool,
        /// F03.28: confere se o modelo chama uma ferramenta de teste (nada é executado).
        #[arg(long)]
        ferramentas: bool,
    },
    /// Servidor HTTP local (só para desenvolvimento e acesso remoto; o produto não abre porta).
    #[cfg(feature = "http")]
    Serve,
    /// Abre o aplicativo: janela nativa com o núcleo no mesmo processo, sem rede (é o padrão).
    App,
    /// Atualiza o Orion: `--check [--apply]` confere o feed assinado; `--rollback` devolve a versão anterior.
    Update {
        #[arg(long)]
        check: bool,
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        rollback: bool,
        /// Instala a atualização já baixada (a que espera o Orion fechar).
        #[arg(long)]
        apply_staged: bool,
        /// Desfaz a atualização que não abriu duas vezes seguidas (roda na tarefa do Windows, com permissão).
        #[arg(long)]
        verify_boot: bool,
    },
    /// Interno: extrai o texto de um documento num processo descartável.
    #[command(hide = true)]
    ExtrairDocumento { arquivo: String, tipo: String },
    /// Backup diário da memória (mantém os últimos N).
    Backup {
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long, default_value_t = 7)]
        keep: usize,
    },
    /// Define ou troca a senha do login (revoga as sessões abertas).
    #[command(name = "set-password")]
    SetPassword {
        #[arg(long)]
        stdin: bool,
    },
    /// Cifra o banco (SQLCipher) com uma senha e gera a chave de recuperação.
    #[command(name = "db-cifrar")]
    DbCifrar {
        #[arg(long)]
        stdin: bool,
    },
    /// Troca a senha do banco cifrado (o banco não é recifrado).
    #[command(name = "db-senha")]
    DbSenha {
        #[arg(long)]
        stdin: bool,
    },
    /// Esqueci a senha do banco: redefine com a chave de recuperação.
    #[command(name = "db-recuperar")]
    DbRecuperar {
        #[arg(long)]
        stdin: bool,
    },
    /// Gera outra chave de recuperação; a anterior deixa de valer.
    #[command(name = "db-nova-recuperacao")]
    DbNovaRecuperacao {
        #[arg(long)]
        stdin: bool,
    },
    /// Apaga o backup em claro que sobra depois de cifrar.
    #[command(name = "db-apagar-claro")]
    DbApagarClaro,
    /// Lê o log cifrado de um dia (padrão: o mais recente).
    Logs {
        #[arg(long)]
        dia: Option<String>,
    },
    /// Guarda a chave de API de um provedor no cofre do sistema.
    Chave {
        provedor: String,
        #[arg(long)]
        stdin: bool,
    },
    /// Modo pânico: corta nuvem, rede, execução, tela e escuta (só sai com --sair).
    Panico {
        #[arg(long)]
        sair: bool,
        #[arg(long)]
        estado: bool,
    },
    /// Segura avisos não urgentes até um horário (HH:MM) ou --sair.
    #[command(name = "nao-perturbe")]
    NaoPerturbe {
        ate: Option<String>,
        #[arg(long)]
        sair: bool,
    },
    /// Memória da tela: estado, ou apagar tudo o que foi guardado.
    Tela {
        #[arg(long)]
        limpar: bool,
    },
    /// Lista os fatos da memória (com id, fonte e data).
    Fatos {
        #[arg(long)]
        duplicados: bool,
    },
    /// Lista as skills válidas e as rejeitadas, com o motivo.
    Skills,
    /// Ponte de desktop: `--parear` cria o token (escopo `ponte`) e o guarda no cofre do sistema.
    Ponte {
        #[arg(long)]
        parear: bool,
    },
    /// Plugins locais: listar, instalar, atualizar, conceder, revogar, remover.
    Plugin {
        #[arg(value_parser = ["listar", "instalar", "atualizar", "conceder", "revogar", "remover"])]
        acao: String,
        /// Pasta do plugin (instalar/atualizar) ou o nome.
        alvo: Option<String>,
    },
    /// Apaga fatos da memória (texto, índice de busca e vetor); pede confirmação.
    Esquecer {
        consulta: String,
        #[arg(long)]
        sim: bool,
    },
    /// F28: canal de ferramentas de tela do modo ao vivo (stdio), aberto pelo agente da sessão com o token
    /// dela. Sem sessão aberta no app, não faz nada.
    #[command(name = "ao-vivo-canal", hide = true)]
    AoVivoCanal,
    /// O Orion como servidor de contexto MCP só de leitura (stdio) para Claude Code, Cursor e Zed.
    #[command(name = "mcp-servidor")]
    McpServidor {
        /// Servidor antigo (um token só): gera um token novo e revoga o anterior.
        #[arg(long)]
        token: bool,
        /// Servidor antigo: revoga o token; nada mais lê.
        #[arg(long)]
        revogar: bool,
        #[command(subcommand)]
        acao: Option<AcaoMcp>,
    },
    /// Converte um arquivo no computador (use '?' de formato para ver as opções).
    Converter {
        arquivo: String,
        formato: String,
        #[arg(long)]
        saida: Option<String>,
    },
    /// Gera a skill estilo-antonio lendo seus repositórios (nasce desativada).
    Estilo {
        repos: Vec<String>,
        #[arg(long, default_value = "claude", value_parser = ["claude", "codex", "gemini"])]
        agente: String,
        #[arg(long)]
        ativar: bool,
        #[arg(long)]
        sim: bool,
    },
    /// Confere instalação, banco, login, chaves, MCP e backup (sem rede).
    Doctor,
    /// Gera o arquivo de início automático do sistema (não ativa sozinho).
    Autostart {
        #[arg(long, value_parser = ["windows", "macos", "linux"])]
        plataforma: Option<String>,
        #[arg(long)]
        install: bool,
        #[arg(long)]
        dir: Option<String>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        ponte: bool,
    },
    /// Sobe os servidores do mcp.json e mostra o estado e as ferramentas de cada um.
    #[command(name = "mcp-check")]
    McpCheck {
        #[arg(long)]
        config: Option<String>,
    },
    /// Importa o export do SurrealDB do legado.
    #[command(name = "import-surreal")]
    ImportSurreal {
        /// Pasta com evento.json, sessao.json... (backup_memoria).
        pasta: String,
        #[arg(long)]
        assistente: Vec<String>,
    },
    /// Fase 0: confere o export do legado (contagens, ensaio de importação e restauração).
    #[command(name = "verify-export")]
    VerifyExport {
        pasta: String,
        #[arg(long)]
        assistente: Vec<String>,
        #[arg(long)]
        env: Option<String>,
        #[arg(long = "google-auth")]
        google_auth: Option<String>,
        #[arg(long)]
        vault: Option<String>,
        #[arg(long = "sem-ensaio")]
        sem_ensaio: bool,
    },
    /// Transcreve áudio ou vídeo para uma nota no 00 Inbox (o áudio vai ao provedor).
    Transcrever {
        /// Arquivo local, ou um link http(s) (precisa do yt-dlp).
        arquivo: String,
        #[arg(long, default_value = "")]
        titulo: String,
        #[arg(long)]
        sim: bool,
        #[arg(long)]
        propor: bool,
    },
    /// Propõe melhorias do prompt de consolidação (não aplica nada).
    #[command(name = "evoluir")]
    EvolvePrompt {
        #[arg(long = "rodadas", default_value_t = 3)]
        rounds: usize,
        #[arg(long)]
        sim: bool,
    },
    /// Automelhoria de inteligência (F26.05): mede, roda, mostra o histórico ou volta a uma versão.
    /// Só local: sem modelo e sem rede.
    #[command(name = "inteligencia")]
    Inteligencia {
        #[arg(value_parser = ["medir", "rodar", "historico", "voltar"], default_value = "medir")]
        acao: String,
        /// Versão para `voltar` (0 = padrão).
        #[arg(long, default_value_t = 0)]
        versao: u32,
    },
    /// O que ficaria pela metade se desligasse agora.
    #[command(name = "posso-desligar")]
    PossoDesligar,
    /// Organizador de Downloads com as suas regras.
    Downloads {
        #[arg(value_parser = ["exemplo", "estado", "conceder", "revogar", "rodar", "desfazer"])]
        acao: String,
        #[arg(long)]
        simular: bool,
        #[arg(long)]
        hoje: bool,
        #[arg(long)]
        sim: bool,
    },
    /// Suas rotinas: listar, exemplo, conceder, revogar.
    Rotina {
        #[arg(value_parser = ["listar", "exemplo", "conceder", "revogar"])]
        acao: String,
        nome: Option<String>,
        #[arg(long)]
        sim: bool,
    },
    /// Presença (E11.6): confirmar ou desfazer o bloqueio ao sair.
    Presenca {
        #[arg(value_parser = ["confirmar", "desfazer", "estado"])]
        acao: String,
    },
    /// Reconhecimento facial local (E11.5): cadastrar, apagar ou estado.
    Rosto {
        #[arg(value_parser = ["cadastrar", "apagar", "estado"])]
        acao: String,
        /// Rótulo do rosto; o padrão é o do dono, o mesmo que a presença e as Configurações usam.
        #[arg(default_value = "antonio")]
        nome: String,
        #[arg(long, default_value_t = 5)]
        fotos: usize,
    },
    /// Legenda ao vivo (E11.7): abre a janela flutuante ou imprime por N segundos.
    Legenda {
        #[arg(long, default_value_t = 0)]
        segundos: u64,
    },
    /// Testa o microfone e a palavra de ativação (sem agente, sem rede, sem gravar nada).
    #[command(name = "wake-test")]
    WakeTest {
        #[arg(long)]
        listar: bool,
        #[arg(long, default_value_t = 30)]
        segundos: u64,
    },
    /// Homologa a palavra "Orion" no seu microfone (F15.06): conta acertos e falsos alarmes, sem gravar áudio.
    #[command(name = "wake-homologar")]
    WakeHomologar {
        /// tudo, positivos ou negativos (as partes podem rodar em dias diferentes)
        #[arg(long, default_value = "tudo")]
        fase: String,
        #[arg(long, default_value_t = 60)]
        tentativas: usize,
        #[arg(long, default_value_t = 2.0)]
        horas: f64,
    },
    /// Recupera a conta com o código salvo no primeiro uso, sem alterar os dados.
    #[command(name="conta-recuperar")]
    ContaRecuperar,
    /// Exporta banco e perfil para um arquivo autenticado, sem tokens ou auth.db.
    #[command(name="backup-exportar")]
    BackupExportar { destino:PathBuf },
    /// Importa um arquivo autenticado para uma pasta NOVA, com nova senha de login.
    #[command(name="backup-importar")]
    BackupImportar { arquivo:PathBuf, pasta:PathBuf, #[arg(long)] recuperacao:bool },
    /// Compacta o vault num zip na pasta indicada (padrão: backups do Orion), sem .git (F06.17).
    #[command(name = "vault-backup")]
    VaultBackup { destino: Option<PathBuf> },
    /// Restaura um backup no lugar do banco (confere antes).
    Restore {
        arquivo: PathBuf,
        #[arg(long)]
        force: bool,
    },
}

fn ler_linha() -> String {
    let mut s = String::new();
    let _ = std::io::stdin().lock().read_line(&mut s);
    s.trim_end_matches(['\r', '\n']).to_string()
}

fn guardar_chave(provedor: &str, stdin: bool) -> i32 {
    use orion_ai::provedores::{catalogado, chave_env};
    let pid = provedor.trim().to_lowercase();
    let chave = if stdin {
        ler_linha().trim().to_string()
    } else {
        rpassword::prompt_password(format!("Chave de API de {pid} (não aparece na tela): ")).unwrap_or_default().trim().to_string()
    };
    if chave.is_empty() {
        eprintln!("chave vazia: nada foi gravado");
        return 1;
    }
    if let Err(e) = orion_ai::secrets::set_secret(&chave_env(&pid), &chave) {
        eprintln!("cofre indisponível ({e}): use {} no ambiente", chave_env(&pid));
        return 1;
    }
    let extra = if catalogado(&pid).is_some() { "" } else { " (fora do catálogo: informe 'url' em ORION_PROVEDORES)" };
    println!("chave de {pid} guardada no cofre como {}{extra}", chave_env(&pid));
    0
}

fn set_password(s: &Settings, stdin: bool) -> anyhow::Result<i32> {
    let senha = if stdin {
        ler_linha()
    } else {
        let a = rpassword::prompt_password("Nova senha do Orion: ")?;
        if a != rpassword::prompt_password("Repita a senha: ")? {
            eprintln!("as senhas não conferem");
            return Ok(1);
        }
        a
    };
    // com perfil do primeiro uso, a conta é a do perfil (a mesma que a janela confere ao entrar)
    let usuario = orion_core::onboarding::Profile::load(&s.data_dir)?.map(|p| p.user).unwrap_or_else(|| s.auth_user.clone());
    let auth = orion_core::auth::AuthService::open(&s.auth_db_path(), &usuario, s.session_ttl_h as f64 * 3600.0)?;
    // A chave dos dados é embrulhada pela mesma senha do login: troca as duas juntas.
    let tem_chave = ["orion.key", "orion-recovery.key"].iter().any(|n| s.data_dir.join(n).is_file());
    if tem_chave {
        let atual = if stdin { ler_linha() } else { rpassword::prompt_password("Senha atual do Orion: ")? };
        if let Err(e) = orion_core::onboarding::rewrap_key(&s.data_dir, &atual, &senha) {
            eprintln!("{e}");
            return Ok(1);
        }
    }
    if let Err(e) = auth.set_password(&senha) {
        eprintln!("{e}");
        return Ok(1);
    }
    println!("senha de '{usuario}' definida; as sessões abertas foram encerradas");
    Ok(0)
}

fn modos(s: &Settings, cmd: &Cmd) -> anyhow::Result<i32> {
    let store = Arc::new(orion_core::dbopen::open_store(&s.db_path())?);
    let ops = Arc::new(Operations::new(store.clone()));
    let m = Modos::new(store, &s.dnd_at, Some(Arc::new(move |e| ops.audit_add(e).map(|_| ()).map_err(Into::into))));
    match cmd {
        Cmd::Panico { estado: true, .. } => println!("{}", if m.panico() { "modo pânico LIGADO" } else { "modo pânico desligado" }),
        Cmd::Panico { sair: true, .. } => match m.sair_panico("cli") {
            Ok(saiu) => println!("{}", if saiu { "modo pânico desligado" } else { "o modo pânico não estava ligado" }),
            Err(e) => {
                eprintln!("{e}");
                return Ok(1);
            }
        },
        Cmd::Panico { .. } => {
            m.entrar_panico("cli")?;
            println!("MODO PÂNICO LIGADO: nuvem, rede e execução cortadas (só o modelo local responde), memória da tela, escuta e jobs de rede parados. Nada volta sozinho: `orion panico --sair`.");
        }
        Cmd::NaoPerturbe { sair: true, .. } => {
            m.desligar_nao_perturbe()?;
            println!("não perturbe manual desligado");
        }
        Cmd::NaoPerturbe { ate: Some(ate), .. } => match m.ligar_nao_perturbe(ate) {
            Ok(fim) => println!("não perturbe até {}", orion_core::util::local(fim).format("%d/%m %H:%M")),
            Err(e) => {
                eprintln!("{e}");
                return Ok(1);
            }
        },
        _ => println!("não perturbe {}", if m.nao_perturbe() { "ligado" } else { "desligado" }),
    }
    Ok(0)
}

fn esquecer(s: &Settings, consulta: &str, sim: bool) -> anyhow::Result<i32> {
    let store = orion_core::dbopen::open_store(&s.db_path())?;
    let achados = match consulta.trim().parse::<i64>() {
        Ok(id) => store.get_fact(id)?.into_iter().collect(),
        Err(_) => store.search_facts(consulta, 20)?,
    };
    if achados.is_empty() {
        println!("nenhum fato casa com isso");
        return Ok(2);
    }
    for f in &achados {
        println!("[{}] {}  (fonte: {})", f.id, f.text, f.source);
    }
    if !sim {
        print!("apagar {} fato(s)? [s/N] ", achados.len());
        let _ = std::io::Write::flush(&mut std::io::stdout());
        if ler_linha().trim().to_lowercase() != "s" {
            println!("nada foi apagado");
            return Ok(1);
        }
    }
    let mut apagados = 0;
    for f in &achados {
        if store.forget_fact(f.id)? {
            apagados += 1;
        }
    }
    println!("{apagados} fato(s) apagado(s) do banco, do índice de busca e dos vetores.\nAtenção: backups antigos (<dados>/backups), mensagens de conversas e notas do vault que repetem o fato NÃO foram tocados.");
    Ok(0)
}

#[cfg(feature = "http")]
async fn serve(s: Settings) -> anyhow::Result<i32> {
    let (host, porta) = (s.host.clone(), s.port);
    #[cfg(windows)]
    let vigiar = s.clone();
    let st = estado::montar(s).await?;
    // F02.05: observa o settings.toml e aplica as edições feitas à mão.
    rotas::resources::register_core(&st);
    #[cfg(windows)]
    cli_db::watch_screen_lock(&vigiar, st.auth.clone());
    let ouvinte = tokio::net::TcpListener::bind((host.as_str(), porta)).await?;
    serve_state(st, ouvinte, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}

/// Liga os trabalhos de fundo (escuta, rotinas, Telegram). Devolve a tarefa do Telegram.
fn iniciar_fundo(st: &estado::Estado) -> Option<tokio::task::JoinHandle<()>> {
    if let Some(legenda)=&st.legenda {
        if let Some(stop)=st.caption_stop.lock().take(){stop();}
        let state=st.clone();
        let stop=orion_core::legenda::iniciar_thread_guarded(legenda.clone(),&st.settings.subtitle_device,std::sync::Arc::new(move||state.modos.panico() || state.modos.nao_perturbe() || state.audio.active() || crate::native_resources::locked()));
        *st.caption_stop.lock()=Some(stop);
    }
    if let Some(e) = &st.escuta {
        e.start();
    }
    if let Some(ex) = &st.executor_rotinas {
        let mut lacos = st.rotinas_fundo.lock();
        for h in lacos.drain(..) { h.abort(); }
        lacos.push(estado::relogio_de_rotinas(st.rotinas.clone(), ex.clone(), st.ops.clone()));
        lacos.push(estado::vigia_de_pastas(st.rotinas.clone(), ex.clone(), st.ops.clone()));
    }
    if let Some(tb) = &st.tarefas_bg {
        tb.retomar_fila();
    }
    // F26.04: roda com ou sem rotinas; para junto com os laços das rotinas em `encerrar_fundo`
    st.rotinas_fundo.lock().push(estado::auditoria_de_dependencias(st.clone()));
    // F19.06: a ponte local do servidor de contexto MCP (Claude Code, Cursor, Zed); só leitura, com
    // credencial por ferramenta; para junto com os laços em `encerrar_fundo`
    st.rotinas_fundo.lock().push(tokio::spawn(orion_core::mcp_ponte::ouvir(st.export.clone(), orion_core::mcp_ponte::endereco(&st.settings.data_dir))));
    // F19.07: a ponte da extensão do navegador (só se ligada); para junto com os laços das rotinas
    if let Some(h) = ponte_navegador::iniciar(st) {
        st.rotinas_fundo.lock().push(h);
    }
    // F23.03: Google Calendar (o laço confere conta conectada, pânico e offline a cada volta)
    st.rotinas_fundo.lock().push(estado::vigia_da_agenda(st.clone()));
    // F21.04: monitores de páginas (o laço confere web, pânico e offline a cada volta)
    st.rotinas_fundo.lock().push(estado::vigia_de_paginas(st.clone()));
    // F22: ponte da casa (PCs e celular, no IP do Tailscale) e gateway da Alexa, só se ligados
    st.rotinas_fundo.lock().extend(ponte_casa::iniciar(st));
    // F26: coleta, monitor da pausa e varredura (cada um confere se a automelhoria está ligada)
    st.automelhoria.start();
    // F26.02: PR automático, dentro da vez dada pela pausa
    st.automelhoria_prs.start();
    // F25.05: o laço do modo jogo só sobe com a detecção automática ligada
    if st.settings.game_mode {
        let m = st.memory.clone();
        let h = orion_core::modo_jogo::spawn_loop(st.modo_jogo.clone(), std::sync::Arc::new(move || m.now()));
        if let Some(old) = st.modo_jogo_fundo.lock().replace(h) { old.abort(); }
    }
    // F20.06: a detecção de reuniões só sobe ligada (opt-in); a gravação por clique vale sem ela
    if st.settings.meetings {
        let m = st.memory.clone();
        let modos = st.modos.clone();
        let avisar: orion_core::reunioes::Avisar = std::sync::Arc::new(move |app: &str| {
            if modos.nao_perturbe() || modos.panico() {
                return;
            }
            let texto = format!("{app}: abra o Orion para gravar e gerar a ata. Nada é gravado sem o seu clique.");
            std::thread::spawn(move || {
                let _ = orion_core::tools::system_tools::notificar("Reunião em andamento", &texto, false, std::time::Duration::from_secs(15));
            });
        });
        let h = orion_core::reunioes::spawn_loop(st.reunioes.clone(), std::sync::Arc::new(move || m.now()), avisar);
        if let Some(old) = st.reunioes_fundo.lock().replace(h) { old.abort(); }
    }
    if let Some(j) = st.jobs.clone() {
        let handle=tokio::spawn(j.run_forever(st.settings.jobs_tick_s));
        if let Some(old)=st.background_jobs.lock().replace(handle) { old.abort(); }
    }
    st.telegram.clone().map(|t| tokio::spawn(t.run()))
}

async fn encerrar_fundo(st: &estado::Estado, tarefa_telegram: Option<tokio::task::JoinHandle<()>>) {
    st.audio.cancel();
    if let Some(stop)=st.caption_stop.lock().take(){stop();}
    if let Some(task)=st.background_jobs.lock().take() { task.abort(); }
    if let Some(task)=st.modo_jogo_fundo.lock().take() { task.abort(); }
    if let Some(task)=st.reunioes_fundo.lock().take() { task.abort(); }
    st.modo_jogo.desligar();
    if let Some(task)=st.vault_sync_task.lock().take() { task.abort(); }
    for task in st.rotinas_fundo.lock().drain(..) { task.abort(); }
    if let Some(tb) = &st.tarefas_bg {
        tb.encerrar();
    }
    // a vez em andamento termina e os processos filhos morrem com ela
    st.automelhoria_prs.stop();
    st.automelhoria.stop();
    if let Some(e) = &st.escuta {
        e.stop();
    }
    if let Some(l) = &st.legenda {
        l.rodando.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    if let Some(t) = tarefa_telegram {
        t.abort();
    }
    if let Some(m) = &st.maestro {
        m.shutdown();
    }
    if let Some(m) = &st.mcp {
        m.stop().await;
    }
    if let Some(e) = &st.extensions {
        e.close().await;
    }
    st.skill_runtime.close();
    if let Some(a) = &st.accounts {
        a.close().await;
    }
    if let Some(h) = &st.mcp_host {
        h.close().await;
    }
    orion_ai::saidas::definir_destino(None);
}

#[cfg(feature = "http")]
async fn serve_state(
    st: estado::Estado,
    ouvinte: tokio::net::TcpListener,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> anyhow::Result<i32> {
    let (host, porta) = (&st.settings.host, st.settings.port);
    let tarefa_telegram = iniciar_fundo(&st);
    let app = rotas::router(st.clone());
    tracing::info!("Orion em http://{host}:{porta}");
    axum::serve(ouvinte, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).with_graceful_shutdown(shutdown).await?;
    encerrar_fundo(&st, tarefa_telegram).await;
    Ok(0)
}

fn rodar(cli: Cli) -> anyhow::Result<i32> {
    if let Some(Cmd::LocalTest { model, gpu, ferramentas }) = &cli.cmd {
        use futures::StreamExt;
        return tokio::runtime::Runtime::new()?.block_on(async {
            let path = std::fs::canonicalize(model)?;
            let generator = embedded::generator(path, *gpu, 0);
            let (messages, tools) = if *ferramentas {
                // A ferramenta de teste só existe aqui: a chamada é conferida e nunca executada.
                let somar = serde_json::json!({"type": "function", "function": {"name": "somar", "description": "Soma dois números.", "parameters": {"type": "object", "properties": {"a": {"type": "number"}, "b": {"type": "number"}}, "required": ["a", "b"]}}});
                (vec![serde_json::json!({"role": "user", "content": "Use a ferramenta somar para calcular 2 + 3."})], vec![somar])
            } else {
                (vec![serde_json::json!({"role": "system", "content": orion_ai::gateway::AVISO_RESERVA}), serde_json::json!({"role": "user", "content": "Responda apenas o resultado: 2 + 2. /no_think"})], vec![])
            };
            let mut stream = generator(messages, tools);
            let mut text = String::new();
            let mut finished = false;
            let mut chamada = None;
            while let Some(event) = stream.next().await {
                match event? {
                    orion_ai::gateway::Event::TextDelta(delta) => text.push_str(&delta),
                    orion_ai::gateway::Event::Finish { .. } => finished = true,
                    orion_ai::gateway::Event::ToolCall(call) if *ferramentas => chamada = Some(call),
                    _ => anyhow::bail!("modelo local tentou usar ferramentas"),
                }
            }
            anyhow::ensure!(finished, "modelo não completou a resposta");
            if *ferramentas {
                let call = chamada.ok_or_else(|| anyhow::anyhow!("o modelo respondeu sem chamar a ferramenta (modelo sem ChatML fica só com texto)"))?;
                anyhow::ensure!(call.name == "somar" && call.error.is_none(), "chamada inválida: {:?}", call.error);
                println!("Teste local concluído: o modelo chamou somar com {}; nada foi executado.", serde_json::Value::Object(call.arguments));
            } else {
                anyhow::ensure!(!text.trim().is_empty(), "modelo não completou a resposta");
                println!("Teste local concluído; worker encerrado e pesos liberados.");
            }
            Ok(0)
        });
    }
    if let Some(Cmd::ExtrairDocumento { arquivo, tipo }) = &cli.cmd {
        return Ok(orion_core::document_extract::principal(arquivo, tipo));
    }
    if let Some(Cmd::Update { check, apply, rollback, apply_staged, verify_boot }) = &cli.cmd {
        // roda na tarefa diária (SYSTEM), sem banco nem senha: antes de carregar configuração
        let mut args = Vec::new();
        for (on, flag) in [(*verify_boot, "--verify-boot"), (*check, "--check"), (*apply, "--apply"), (*rollback, "--rollback"), (*apply_staged, "--apply-staged")] {
            if on {
                args.push(flag.to_string());
            }
        }
        let pasta = std::env::current_exe()?.parent().map(PathBuf::from).unwrap_or_default();
        return Ok(orion_updater::executar(&args, &pasta));
    }
    let mut s = Settings::load()?;
    // F18.06: a chave geral da câmera vale desde a abertura (o Face ID usa a câmera antes do login)
    orion_core::camera_privacy::configure(&s.data_dir);
    // F27.02: a barreira de rede vale desde o início, inclusive antes do login (2FA pelo Telegram)
    orion_ai::rede::set_offline(s.offline);
    orion_vault::set_offline(s.offline);
    let cmd = cli.cmd.unwrap_or(Cmd::App);
    // a CLI vê o mesmo perfil do primeiro uso que o app (conta, vault, projetos); o app aplica o seu ao montar o núcleo
    if !matches!(cmd, Cmd::App) {
        if let Ok(Some(p)) = orion_core::onboarding::Profile::load(&s.data_dir) {
            p.apply(&mut s);
        }
    }
    // comandos que cuidam da própria senha não passam pelo prompt automático
    // `mcp-servidor` também: aberto pela ferramenta, sem terminal, fala com o app pela ponte (F19.06)
    let cuida_da_senha = matches!(cmd, Cmd::App | Cmd::McpServidor { .. } | Cmd::AoVivoCanal | Cmd::ContaRecuperar | Cmd::BackupImportar { .. } | Cmd::BackupExportar { .. } | Cmd::DbCifrar { .. } | Cmd::DbSenha { .. } | Cmd::DbRecuperar { .. } | Cmd::DbNovaRecuperacao { .. } | Cmd::DbApagarClaro);
    if !cuida_da_senha {
        cli_db::unlock_if_needed(&s)?;
    }
    log::setup(&s.log_level, s.log_json, cli_db::encrypted_log(&s), &s.data_dir, orion_core::dbopen::is_encrypted(&s.db_path()));
    // Sem console (app aberto pela janela) o pânico ia só para o stderr e sumia: vai também para o log.
    let padrao = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // F26.01: o pânico vira evidência da fila de automelhoria (só com ela ligada; vai para arquivo, porque
        // o pânico que derruba o processo não espera o banco)
        orion_core::self_improve::capture::panic(info);
        tracing::error!("pânico: {info}");
        padrao(info);
    }));
    match &cmd {
        Cmd::DbCifrar { stdin } => cli_db::cifrar(&s, *stdin),
        Cmd::DbSenha { stdin } => cli_db::trocar_senha(&s, *stdin),
        Cmd::DbRecuperar { stdin } => cli_db::recuperar(&s, *stdin),
        Cmd::DbNovaRecuperacao { stdin } => cli_db::nova_recuperacao(&s, *stdin),
        Cmd::DbApagarClaro => cli_db::apagar_claro(&s),
        Cmd::Logs { dia } => cli_db::ler_logs(&s, dia.as_deref()),
        Cmd::LocalTest { .. } => Ok(0),
        Cmd::ExtrairDocumento { .. } => Ok(0),
        Cmd::AoVivoCanal => cli_extra::ao_vivo_canal(&s),
        Cmd::McpServidor { token, revogar, acao: None } => cli_extra::mcp_servidor(&s, *token, *revogar),
        Cmd::McpServidor { acao: Some(AcaoMcp::Conectar { ferramenta, projeto, permissoes, dias, escrever }), .. } => {
            cli_db::unlock_if_needed(&s)?;
            cli_extra::mcp_conectar(&s, ferramenta, projeto.as_deref(), permissoes.as_deref(), *dias, *escrever)
        }
        Cmd::McpServidor { acao: Some(AcaoMcp::Desconectar { ferramenta }), .. } => {
            cli_db::unlock_if_needed(&s)?;
            cli_extra::mcp_desconectar(&s, ferramenta)
        }
        Cmd::McpServidor { acao: Some(AcaoMcp::Clientes), .. } => {
            cli_db::unlock_if_needed(&s)?;
            cli_extra::mcp_clientes(&s)
        }
        Cmd::Converter { arquivo, formato, saida } => cli_extra::converter(&s, arquivo, formato, saida.as_deref()),
        Cmd::Estilo { repos, agente, ativar, sim } => cli_extra::estilo(&s, repos, agente, *ativar, *sim),
        Cmd::Doctor => cli_extra::doctor(&s),
        Cmd::Autostart { plataforma, install, dir, force, ponte } => cli_extra::autostart(&s, plataforma.as_deref(), *install, dir.as_deref(), *force, *ponte),
        Cmd::McpCheck { config } => cli_extra::mcp_check(&s, config.as_deref()),
        Cmd::ImportSurreal { pasta, assistente } => cli_extra::import_surreal(&s, pasta, assistente),
        Cmd::VerifyExport { pasta, assistente, env, google_auth, vault, sem_ensaio } => {
            cli_extra::verify_export(pasta, assistente, env.as_deref(), google_auth.as_deref(), vault.as_deref(), *sem_ensaio)
        }
        Cmd::Transcrever { arquivo, titulo, sim, propor } => cli_extra::transcrever(&s, arquivo, titulo, *sim, *propor),
        Cmd::EvolvePrompt { rounds, sim } => cli_extra::evolve_prompt(&s, *rounds, *sim),
        Cmd::Inteligencia { acao, versao } => cli_extra::inteligencia(&s, acao, *versao),
        Cmd::PossoDesligar => cli_extra::posso_desligar(&s),
        Cmd::Downloads { acao, simular, hoje, sim } => cli_extra::downloads(&s, acao, *simular, *hoje, *sim),
        Cmd::Rotina { acao, nome, sim } => cli_extra::rotina(&s, acao, nome.as_deref(), *sim),
        Cmd::Presenca { acao } => cli_extra::presenca(&s, acao),
        Cmd::Rosto { acao, nome, fotos } => cli_extra::rosto(&s, acao, nome, *fotos),
        Cmd::Legenda { segundos } => cli_extra::legenda(&s, *segundos),
        Cmd::WakeTest { listar, segundos } => cli_extra::wake_test(&s, *listar, *segundos),
        Cmd::WakeHomologar { fase, tentativas, horas } => cli_extra::wake_homologar(&s, fase, *tentativas, *horas),
        Cmd::App => appmode::run(s, cli.background),
        Cmd::Update { .. } => unreachable!("tratado antes da configuração"),
        #[cfg(feature = "http")]
        Cmd::Serve => tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(serve(s)),
        Cmd::ContaRecuperar => {
            let code=zeroize::Zeroizing::new(rpassword::prompt_password("Código do arquivo de recuperação: ")?);
            let password=zeroize::Zeroizing::new(rpassword::prompt_password("Nova senha do Orion: ")?);
            let confirmation=zeroize::Zeroizing::new(rpassword::prompt_password("Confirme a nova senha: ")?);
            anyhow::ensure!(*password==*confirmation,"as senhas não coincidem");
            let novo=orion_core::onboarding::recover_account(&s,&code,&password)?;
            let _=orion_ai::secrets::delete_secret("ORION_HELLO_LOGIN");
            println!("Senha recuperada. Entre com a nova senha; configure o Hello novamente se o utilizava.");
            println!("NOVO CÓDIGO DE RECUPERAÇÃO (o anterior deixou de valer; guarde fora deste computador):\n\n    {}\n",*novo);
            Ok(0)
        },
        Cmd::BackupExportar { destino } => {
            let senha=zeroize::Zeroizing::new(rpassword::prompt_password("Senha do Orion: ")?);
            onboarding::unlock(&s,&senha)?;
            let key=onboarding::BACKUP_KEY.lock().clone().ok_or_else(||anyhow::anyhow!("este perfil não foi criado no primeiro uso"))?;
            let store=orion_core::dbopen::open_store(&s.db_path())?;
            let file=orion_core::onboarding_backup::export(&store,&s.data_dir,destino,&key)?;
            println!("Backup cifrado exportado: {}",file.display());Ok(0)
        },
        Cmd::BackupImportar { arquivo,pasta,recuperacao } => {
            let credential=zeroize::Zeroizing::new(rpassword::prompt_password(if *recuperacao {"Código de recuperação: "}else{"Senha do backup: "})?);
            let password=zeroize::Zeroizing::new(rpassword::prompt_password("Nova senha do Orion: ")?);
            let confirmation=zeroize::Zeroizing::new(rpassword::prompt_password("Confirme a nova senha: ")?);
            anyhow::ensure!(*password==*confirmation,"as senhas não coincidem");
            orion_core::onboarding_backup::restore(arquivo,pasta,&credential,*recuperacao,&password)?;
            println!("Backup conferido e restaurado em {}. Tokens e integrações precisam ser conectados novamente.",pasta.display());Ok(0)
        },
        Cmd::Backup { dir, keep } => {
            let store = orion_core::dbopen::open_store(&s.db_path())?;
            let feito = store.daily_backup(&dir.clone().unwrap_or_else(|| s.data_dir.join("backups")), *keep)?;
            match feito {
                Some(p) => println!("backup: {}", p.display()),
                None => println!("backup de hoje já existe"),
            }
            Ok(0)
        }
        Cmd::VaultBackup { destino } => {
            let vault = s.vault_dir.clone().or_else(orion_vault::detect_vault_path).ok_or_else(|| anyhow::anyhow!("nenhum vault configurado (vault_dir)"))?;
            let pasta = destino.clone().unwrap_or_else(|| s.data_dir.join("backups"));
            let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let (zip, n) = orion_core::vault_backup::zip_vault(&vault, &pasta, agora)?;
            println!("backup do vault: {} ({n} arquivos)", zip.display());
            Ok(0)
        }
        Cmd::SetPassword { stdin } => set_password(&s, *stdin),
        Cmd::Chave { provedor, stdin } => Ok(guardar_chave(provedor, *stdin)),
        Cmd::Panico { .. } | Cmd::NaoPerturbe { .. } => modos(&s, &cmd),
        Cmd::Tela { limpar } => {
            let store = orion_core::dbopen::open_store(&s.db_path())?;
            if *limpar {
                println!("{} registro(s) de tela apagado(s)", store.clear_screen()?);
            } else {
                let estado = if s.screen_memory { "ligada" } else { "desligada (ORION_SCREEN_MEMORY)" };
                let pausa = if store.counter_get("tela:pausa") != 0 { " e pausada" } else { "" };
                println!("memória da tela {estado}{pausa}: {} registro(s), guarda {} dia(s)", store.screen_count(0.0), s.screen_retention_days);
            }
            Ok(0)
        }
        Cmd::Fatos { duplicados } => {
            let store = orion_core::dbopen::open_store(&s.db_path())?;
            if *duplicados {
                let pares = store.duplicate_facts(0.75)?;
                for (a, b, j) in &pares {
                    println!("{:.0}%  [{}] {}\n     [{}] {}", j * 100.0, a.id, a.text, b.id, b.text);
                }
                println!("{} par(es); apague um com `orion esquecer <id>`", pares.len());
            } else {
                for f in store.facts()? {
                    println!("[{}] {}  (fonte: {})", f.id, f.text, f.source);
                }
            }
            Ok(0)
        }
        Cmd::Skills => {
            let cat = orion_core::skills::SkillCatalog::new(&s.effective_skills_dir(), vec![]);
            println!("pasta: {}", s.effective_skills_dir().display());
            for sk in cat.skills.values() {
                let avisos: String = sk.avisos.iter().map(|a| format!("  ({a})")).collect();
                println!("[ok]  {}: {}{avisos}", sk.nome, sk.descricao.chars().take(80).collect::<String>());
            }
            for r in &cat.rejeitadas {
                println!("[rejeitada] {}: {}", r.pasta, r.motivo);
            }
            if cat.skills.is_empty() && cat.rejeitadas.is_empty() {
                println!("nenhuma skill (crie <pasta>/<nome>/SKILL.md)");
            }
            Ok(0)
        }
        Cmd::Esquecer { consulta, sim } => esquecer(&s, consulta, *sim),
        Cmd::Ponte { parear } => Ok(cli_extra::ponte(&s, *parear)),
        Cmd::Plugin { acao, alvo } => Ok(cli_extra::plugin(&s, acao, alvo.as_deref())),
        Cmd::Restore { arquivo, force } => {
            let contagens = match Store::verify_backup(arquivo) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("backup recusado: {e}");
                    return Ok(1);
                }
            };
            if s.db_path().exists() && !force {
                eprintln!(
                    "{} já existe; pare o Orion e use --force para substituir (o banco atual é perdido: faça `orion backup` antes)",
                    s.db_path().display()
                );
                return Ok(1);
            }
            Store::restore(arquivo, &s.db_path())?;
            let resumo: Vec<String> = contagens.iter().filter(|(_, n)| *n > 0).map(|(t, n)| format!("{t}={n}")).collect();
            println!("restaurado em {}: {}", s.db_path().display(), resumo.join(", "));
            Ok(0)
        }
    }
}

/// Executável de janela não tem console: para a CLI, anexa o do terminal que a chamou e liga a ele
/// só os fluxos que estiverem sem destino (saída redirecionada continua redirecionada).
#[cfg(windows)]
fn anexar_console() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(n: u32) -> *mut c_void;
        fn SetStdHandle(n: u32, h: *mut c_void) -> i32;
        fn AttachConsole(pid: u32) -> i32;
        fn CreateFileW(nome: *const u16, acesso: u32, comp: u32, sa: *mut c_void, disp: u32, flags: u32, modelo: *mut c_void) -> *mut c_void;
    }
    const ENTRADA: u32 = -10i32 as u32;
    const SAIDA: u32 = -11i32 as u32;
    const ERRO: u32 = -12i32 as u32;
    const ANEXAR_PAI: u32 = u32::MAX;
    fn sem_destino(h: *mut c_void) -> bool {
        h.is_null() || h as isize == -1
    }
    unsafe {
        let faltando: Vec<u32> = [ENTRADA, SAIDA, ERRO].into_iter().filter(|n| sem_destino(GetStdHandle(*n))).collect();
        // tudo já tem destino (pipe, arquivo, console próprio), ou não há terminal pai (duplo clique)
        if faltando.is_empty() || AttachConsole(ANEXAR_PAI) == 0 {
            return;
        }
        let abrir = |nome: &str, acesso: u32| -> *mut c_void {
            let w: Vec<u16> = nome.encode_utf16().chain(std::iter::once(0)).collect();
            // GENERIC_READ/WRITE, FILE_SHARE_READ|WRITE, OPEN_EXISTING
            CreateFileW(w.as_ptr(), acesso, 3, std::ptr::null_mut(), 3, 0, std::ptr::null_mut())
        };
        for n in faltando {
            let h = if n == ENTRADA { abrir("CONIN$", 0x8000_0000) } else { abrir("CONOUT$", 0x4000_0000) };
            if !sem_destino(h) {
                SetStdHandle(n, h);
            }
        }
    }
}

#[cfg(windows)]
fn caixa_de_erro(texto: &str) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(janela: *mut c_void, texto: *const u16, titulo: *const u16, tipo: u32) -> i32;
    }
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    unsafe {
        MessageBoxW(std::ptr::null_mut(), w(texto).as_ptr(), w("Orion não abriu").as_ptr(), 0x10); // MB_ICONERROR
    }
}

fn main() {
    // Processo filho do primeiro uso: só a interface (Dioxus), sem núcleo; o principal atende os pedidos.
    if std::env::var_os(orion_onboarding::CHILD_ENV).is_some() {
        let code = match orion_onboarding::run_child() {
            Ok(()) => 0,
            Err(_) => 1,
        };
        std::process::exit(code);
    }
    // Processo filho da ilha de desktop: só a interface, eventos e pedidos por JSON.
    if std::env::var_os(orion_island::CHILD_ENV).is_some() {
        orion_island::app::run();
        std::process::exit(0);
    }
    // Processo filho da barra de voz (F15.07) ou das legendas sobre a tela (F15.08): só a interface.
    if std::env::var_os(orion_island::overlay::CHILD_ENV).is_some() {
        orion_island::overlay::run();
        std::process::exit(0);
    }
    // Processo filho da janela principal: só a interface (Dioxus), sem núcleo; o principal atende os pedidos.
    if std::env::var_os(orion_main::CHILD_ENV).is_some() {
        let code = match orion_main::run_child() {
            Ok(()) => 0,
            Err(_) => 1,
        };
        std::process::exit(code);
    }
    #[cfg(windows)]
    anexar_console();
    let codigo = match rodar(Cli::parse()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("erro: {e:#}");
            // sem console (duplo clique ou início com o Windows) ninguém leria o erro: mostra numa caixa
            #[cfg(windows)]
            if std::env::args().skip(1).all(|a| a == "--background" || a == "app") {
                caixa_de_erro(&format!("{e:#}"));
            }
            1
        }
    };
    std::process::exit(codigo);
}
