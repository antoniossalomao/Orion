//! As páginas de Configurações como dados: grupos, seções, linhas e controles, mais a busca por
//! palavra-chave e os valores (padrão do desenho + o que o núcleo informa no `init`).
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Ok,
    Warn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Btn {
    Normal,
    Danger,
}

/// Controle à direita de uma linha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ctl {
    Switch(&'static str, bool),
    /// Escolha única entre poucas opções (índice guardado).
    Seg(&'static str, &'static [&'static str], usize),
    Text(&'static str, &'static str, bool),
    /// Botões `(ação, rótulo, tipo)`.
    Btns(&'static [(&'static str, &'static str, Btn)]),
    Badge(&'static str, Tone),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Row { title: &'static str, desc: &'static str, ctl: Ctl },
    /// Texto de apoio abaixo do título da seção.
    Lede(&'static str),
    /// Linha de leitura com marca (o que vale sempre).
    Check(&'static str),
    /// Barra de uso: rótulo, percentual e detalhe.
    Bar(&'static str, u8, &'static str),
    /// Barras que o núcleo informa no `init`: chave da lista e o texto quando ela vem vazia.
    Bars(&'static str, &'static str),
    /// Linhas de estado que o núcleo informa no `init`: chave da lista e o texto quando ela vem vazia.
    Status(&'static str, &'static str),
    /// Número grande com legenda.
    Stat(&'static str, &'static str),
    /// Matriz evento × canal (Windows, Som, Telegram): chave do botão ou `None` onde o canal não existe.
    Matrix(&'static [(&'static str, [Option<&'static str>; 3])]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub title: &'static str,
    pub items: &'static [Item],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub id: &'static str,
    pub label: &'static str,
    pub keywords: &'static str,
    pub sections: &'static [Section],
}

pub struct Group {
    pub label: &'static str,
    pub pages: &'static [Page],
}

use Btn::*;
use Ctl::*;
use Item::*;

const fn row(title: &'static str, desc: &'static str, ctl: Ctl) -> Item {
    Row { title, desc, ctl }
}
const fn sec(title: &'static str, items: &'static [Item]) -> Section {
    Section { title, items }
}

const GERAL: Page = Page {
    id: "geral",
    label: "Geral",
    keywords: "idioma fonte texto largura escala densidade movimento tom respostas notificações sons não perturbe",
    sections: &[
        sec("Interface", &[
            row("Idioma", "", Seg("lang", &["Português", "English"], 0)),
            row("Escala da interface", "Também com Ctrl + e Ctrl −", Seg("scale", &["90%", "100%", "115%", "130%", "150%"], 1)),
            row("Densidade", "Altura das linhas na barra lateral e nas listas", Seg("density", &["Confortável", "Compacta"], 0)),
            row("Movimento", "Reduzido desliga o texto em tempo real e a rotação do grafo", Seg("motion", &["Sistema", "Reduzido"], 0)),
        ]),
        sec("Conversa", &[
            row("Fonte do chat", "Usada nas respostas do Orion", Seg("font", &["Geist", "Sistema"], 0)),
            row("Tamanho do texto", "", Seg("size", &["Pequeno", "Médio", "Grande"], 1)),
            row("Largura da transcrição", "", Seg("width", &["Estreita", "Média", "Larga"], 1)),
        ]),
        sec("Estilo das respostas", &[
            row("Tom das respostas", "Vale para todos os projetos; cada projeto pode ter instruções próprias", Seg("tone", &["Conciso", "Normal", "Detalhado"], 0)),
            row("Instruções extras", "Opcional. Ex.: sem preâmbulo, código completo", Text("tone_text", "Como o Orion deve responder", false)),
        ]),
        sec("Avisos", &[
            Matrix(&[
                ("Aprovação pendente", [Some("notif.0"), Some("sound.0"), None]),
                ("Resposta pronta em segundo plano", [Some("notif.3"), Some("sound.1"), None]),
                ("Rotina concluída", [Some("notif.1"), Some("sound.2"), Some("tg.2")]),
                ("Tarefa em segundo plano terminou", [Some("notif.2"), None, Some("tg.3")]),
                ("Lembretes e agendamentos", [None, None, Some("tg.0")]),
                ("Cota, custos e briefing", [None, None, Some("tg.4")]),
            ]),
            Lede("Mudar o Telegram aplica na hora; aviso desligado lá continua no app."),
            row("Não perturbe", "Silencia notificações e sons. Rotinas e Telegram continuam.", Switch("dnd", false)),
        ]),
    ],
};

const CONTA: Page = Page {
    id: "conta",
    label: "Conta",
    keywords: "nome apelido senha sair foto perfil",
    sections: &[
        sec("Perfil", &[
            row("Foto de perfil", "PNG, JPEG ou WebP, até 10 MB", Btns(&[("avatar.pick", "Alterar", Normal)])),
            row("Nome completo", "", Text("name", "Seu nome", false)),
            row("Como o Orion deve te chamar", "Aparece na saudação e na barra lateral", Text("call", "Apelido", false)),
        ]),
        sec("Sessão", &[row("Sair deste computador", "Pede a senha de novo para entrar", Btns(&[("logout", "Sair", Normal)]))]),
    ],
};

const PRIVACIDADE: Page = Page {
    id: "privacidade",
    label: "Privacidade",
    keywords: "modo autônomo permissões nunca sai pausar apagar histórico ferramentas computador web abrir apps confirmação autorização",
    sections: &[
        sec("Ferramentas", &[
            Lede("Autorize uma vez neste computador; dá para mudar aqui depois. Sem confirmação por ação, o Orion pode abrir apps, executar comandos, alterar arquivos e usar a web, inclusive após ler documentos externos."),
            row("Ferramentas do computador", "Arquivos, aplicativos, comandos e automação", Switch("tools.0", false)),
            row("Ferramentas da web", "Busca e acesso à web com os serviços configurados", Switch("tools.1", false)),
            row("Sem confirmação a cada ação", "Desligado, volta a pedir aprovação onde ela é exigida", Switch("tools.2", false)),
            Lede("Alterar o código do próprio Orion continua exigindo aprovação específica. Pânico e registro de ações seguem ativos."),
        ]),
        sec("Modo autônomo", &[row("Modo autônomo", "Permite mais passos por pedido", Switch("auto", false))]),
        sec("Sempre sem aprovação", &[
            Check("Ler arquivos e listar pastas (menos senhas, chaves e pastas bloqueadas)"),
            Check("Gravar notas no vault e commit na main"),
            Check("Busca na web sem dados pessoais"),
            Check("Comandos de leitura (git status, cargo check)"),
        ]),
        sec("Nunca sai do computador", &[
            Check("Senhas e chaves (filtradas antes de enviar)"),
            Check("Documentos pessoais (RG, CPF, banco: mascarados)"),
            Lede("Cada resposta que usou uma API de fora mostra um ícone discreto; clicando, aparece o que saiu e para qual provedor."),
        ]),
        sec("Parada e dados", &[
            row("Pausar tudo", "Corta ferramentas de escrita, rede e execução até você retomar", Btns(&[("panic", "Pausar", Normal)])),
            row("Apagar histórico de conversas", "Remove as conversas deste computador. As notas no vault continuam.", Btns(&[("wipe", "Apagar", Danger)])),
        ]),
    ],
};

const MODELOS: Page = Page {
    id: "modelos",
    label: "Modelos",
    keywords: "auto claude codex gemini groq cohere openrouter nvidia orion provedores ordem chaves llama.cpp qwen fallback baixar locais gpu",
    sections: &[
        sec("Seletor do chat", &[
            Lede("Claude, Codex e Gemini usam as assinaturas pelas CLIs oficiais. Orion usa as APIs gratuitas e o modelo local."),
            row("Padrão para conversas novas", "", Seg("model", &["Auto", "Claude", "Codex", "Gemini", "Orion"], 0)),
        ]),
        sec("Ordem das APIs gratuitas", &[
            Lede("Quando uma cota acaba, passa para a próxima. Se todas acabarem ou não houver internet, usa o modelo local."),
            Status("modelos.ordem", "Nenhuma API gratuita com chave. Sem chave, o Orion usa o modelo local."),
        ]),
        sec("Chaves de API", &[
            Lede("Guardadas no cofre do sistema (Credential Manager). Não aparecem na tela nem em log."),
            row("Gemini", "Também usada pela voz", Btns(&[("key.gemini", "Trocar", Normal)])),
            row("Groq", "Obtenha em console.groq.com", Btns(&[("key.groq", "Chave", Normal)])),
            row("Cohere", "Obtenha em dashboard.cohere.com", Btns(&[("key.cohere", "Trocar", Normal)])),
        ]),
        sec("Modelo local", &[
            Lede("Reserva sem internet. O Orion roda só na GPU."),
            Status("modelos.locais", "Nenhum modelo local instalado."),
            row("Baixar outro modelo", "Mostra só os que cabem na sua placa de vídeo", Btns(&[("local.list", "Escolher", Normal)])),
        ]),
    ],
};

const USO: Page = Page {
    id: "uso",
    label: "Uso",
    keywords: "limite tokens cotas painel semana gemini groq brave claude codex",
    sections: &[
        sec("APIs gratuitas", &[
            Lede("Chamadas que o próprio Orion registrou. As cotas viram à meia-noite; a do Brave, no dia 1º."),
            Bars("uso.apis", "Nenhuma cota gratuita configurada."),
        ]),
        sec("Assinaturas", &[
            Lede("Estimativa local em chamadas pelas CLIs na semana, não o uso oficial da assinatura."),
            Bars("uso.assinaturas", "Nenhum teto semanal configurado para as CLIs. Sem teto, o Orion não conta esse uso."),
        ]),
    ],
};

const MEMORIA: Page = Page {
    id: "memoria",
    label: "Memória e fontes",
    keywords: "vault fatos grafo pasta commit diário calendário email web repositório sincronizar backup",
    sections: &[
        sec("Memória no vault", &[
            Lede("A memória é o vault: notas ligadas por wikilinks."),
            row("Usar fatos nas respostas", "", Switch("mem.facts", true)),
            row("Usar conversas anteriores", "", Switch("mem.conversations", true)),
            row("Sincronizar o vault com o GitHub", "Pull, commit e push sozinho: ao abrir, a cada 15 minutos e ao fechar", Switch("mem.sync", true)),
            row("Backup do vault", "Gera um zip na pasta de backups, sem o .git", Btns(&[("vault.backup", "Gerar zip", Normal)])),
            row("Grafo", "Abre o grafo das notas do vault", Btns(&[("graph.open", "Abrir", Normal)])),
        ]),
        sec("Fontes", &[
            Lede("Só fontes ligadas entram na busca de memória e nas ferramentas relacionadas."),
            row("Diário", "Notas do dia no vault", Switch("src.daily", true)),
            row("Calendário", "Eventos da agenda", Switch("src.calendar", false)),
            row("E-mail", "Só leitura", Switch("src.email", false)),
            row("Repositórios", "README e issues dos projetos conectados", Switch("src.repos", false)),
            row("Web", "Busca sem dados pessoais", Switch("src.web", true)),
        ]),
    ],
};

const CONECTORES: Page = Page {
    id: "conectores",
    label: "Conectores e automações",
    keywords: "mcp skills plugins wasm importar claude codex telegram rotinas downloads briefing pesquisa agenda revisão",
    sections: &[
        sec("Servidores MCP", &[
            Lede("Por comando local (stdio) ou URL (HTTP), definidos no mcp.json da pasta do Orion."),
            row("Nenhum servidor configurado", "Adicione para as ferramentas aparecerem no chat", Btns(&[("mcp.add", "Adicionar", Normal)])),
            row("Importar do Claude e do Codex", "Lê mcp.json, configs e skills já instaladas neste PC", Btns(&[("import.scan", "Procurar", Normal)])),
        ]),
        sec("Skills", &[
            Lede("Pastas com SKILL.md, no formato das skills do Claude."),
            row("auditoria-seguranca", "Revisão de segurança de mudanças", Switch("skill.0", true)),
            row("revisar-rust", "Unsafe, memória, concorrência e FFI", Switch("skill.1", true)),
        ]),
        sec("Automações", &[
            row("Briefing da manhã", "Resumo do dia com agenda e pendências", Switch("auto.briefing", false)),
            row("Pesquisa em segundo plano", "Junta fontes e salva no vault", Switch("auto.research", false)),
            row("Telegram", "Avisos e aprovações pelo bot", Switch("auto.telegram", false)),
        ]),
    ],
};

const VOZ: Page = Page {
    id: "voz",
    label: "Voz e câmera",
    keywords: "palavra orion palmas idioma estilo mini barra presença onde eu deixei rosto legenda objetos charon",
    sections: &[
        sec("Voz", &[
            row("Palavra Orion", "Acorda o Orion por voz, reconhecida no computador", Switch("voice.wake", true)),
            row("Palmas", "Duas palmas só abrem; nunca aprovam nem executam", Switch("voice.claps", false)),
            row("Voz do Orion", "Charon, calma. Usa a mesma chave do Gemini.", Badge("Charon", Tone::Plain)),
            row("Crédito de voz do mês", "Ao chegar no teto, a voz fica indisponível até o dia 1º", Badge("US$ 0,40 de 10", Tone::Plain)),
        ]),
        sec("Câmera", &[
            Lede("Começa desligada. Nada é gravado; o que a câmera vê fica no computador."),
            row("Presença", "Reconhece quando você chega ou sai", Switch("cam.presence", false)),
            row("Onde eu deixei", "Lembra onde ficaram objetos que você mostrou", Switch("cam.objects", false)),
            row("Rosto", "Desbloqueia pausa e senha com Face ID", Switch("cam.face", false)),
            row("Legenda", "Descreve na ilha o que a câmera vê", Switch("cam.caption", false)),
        ]),
    ],
};

const SISTEMA: Page = Page {
    id: "sistema",
    label: "Sistema",
    keywords: "ram memória inicialização atalho mica bandeja atualizações backup drive pastas versão atalhos teclado comandos terminais maestro agentes sobre obelyx licença",
    sections: &[
        sec("Memória RAM", &[Stat("296 MB", "em uso agora"), Bar("Núcleo e interface", 28, "84 MB"), Bar("Índice vetorial", 63, "188 MB")]),
        sec("Janela", &[
            row("Atalho global Ctrl + Alt + Espaço", "Abre a ilha de qualquer app. Ctrl + Alt + O captura rápida · Ctrl + Alt + P pânico", Badge("ativo", Tone::Ok)),
            row("Fundo Mica", "Transparência do Windows 11 na barra lateral", Switch("sys.mica", true)),
            row("Iniciar com o Windows", "Abre minimizado na bandeja; fechar a janela também vai para a bandeja", Switch("sys.boot", false)),
        ]),
        sec("Maestro", &[
            Lede("O terminal que planeja as missões: divide o pedido, escolhe quem faz cada parte e monta o canvas."),
            row("Quem é o Maestro", "", Seg("maestro", &["Claude", "Codex", "Orion"], 0)),
        ]),
        sec("Atualizações e backup", &[
            row("Atualizações", "Baixa do GitHub Releases em segundo plano e instala ao fechar", Badge("em dia", Tone::Plain)),
            row("Backup no Google Drive", "Banco e configurações, criptografados", Badge("ontem, 03:00", Tone::Ok)),
            row("Exportar ou importar", "Para trocar de PC", Btns(&[("export", "Exportar", Normal), ("import", "Importar", Normal)])),
        ]),
        sec("Avançado", &[
            row("Mostrar avançado", "Opções perigosas ou de suporte", Switch("sys.advanced", false)),
            row("Logs de depuração", "Arquivos de log detalhados para suporte", Btns(&[("logs.open", "Abrir pasta", Normal)])),
        ]),
        sec("Sobre", &[
            row("Orion", "Um produto da Obelyx, empresa de software, automação e sites sob medida", Badge(env!("CARGO_PKG_VERSION"), Tone::Plain)),
            row("Licença", "Todos os direitos reservados. Código-fonte privado.", Badge("proprietária", Tone::Plain)),
        ]),
    ],
};

pub const GROUPS: [Group; 3] = [
    Group { label: "Você", pages: &[GERAL, CONTA, PRIVACIDADE] },
    Group { label: "Orion", pages: &[MODELOS, USO, MEMORIA, CONECTORES] },
    Group { label: "Este computador", pages: &[VOZ, SISTEMA] },
];

pub fn pages() -> impl Iterator<Item = &'static Page> {
    GROUPS.iter().flat_map(|g| g.pages.iter())
}

pub fn page(id: &str) -> Option<&'static Page> {
    pages().find(|p| p.id == id)
}

fn fold(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' => 'u',
        'ç' => 'c',
        c => c,
    }).collect()
}

/// Páginas que casam com a busca (rótulo, palavras-chave ou títulos das linhas), sem acento nem caixa.
pub fn search(q: &str) -> Vec<&'static Page> {
    let q = fold(q.trim());
    pages()
        .filter(|p| {
            if q.is_empty() {
                return true;
            }
            let mut hay = format!("{} {}", p.label, p.keywords);
            for s in p.sections {
                hay.push(' ');
                hay.push_str(s.title);
                for i in s.items {
                    if let Row { title, desc, .. } = i {
                        hay.push_str(&format!(" {title} {desc}"));
                    }
                }
            }
            fold(&hay).contains(&q)
        })
        .collect()
}

/// Uma barra que o núcleo informou (lista em `Item::Bars`).
#[derive(Clone, Debug, PartialEq)]
pub struct BarData {
    pub label: String,
    pub pct: u8,
    pub detail: String,
}

/// Uma linha de estado que o núcleo informou (lista em `Item::Status`).
#[derive(Clone, Debug, PartialEq)]
pub struct StatusData {
    pub title: String,
    pub desc: String,
    pub badge: String,
    pub tone: Tone,
}

/// Teto de itens lidos de uma lista do núcleo.
const MAX_LIST: usize = 32;

fn txt(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Valores atuais: o padrão do desenho, sobrescrito pelo que o núcleo informou.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(HashMap<String, Value>);

impl Values {
    pub fn from_init(init: &Value) -> Self {
        let mut v = HashMap::new();
        if let Some(o) = init.get("values").and_then(Value::as_object) {
            for (k, x) in o {
                v.insert(k.clone(), x.clone());
            }
        }
        Self(v)
    }
    pub fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key.to_string(), value);
    }
    pub fn on(&self, key: &str, default: bool) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(default)
    }
    pub fn pick(&self, key: &str, default: usize) -> usize {
        self.0.get(key).and_then(Value::as_u64).map_or(default, |n| n as usize)
    }
    pub fn text(&self, key: &str) -> String {
        self.0.get(key).and_then(Value::as_str).unwrap_or("").to_string()
    }
    pub fn flip(&mut self, key: &str, default: bool) -> bool {
        let n = !self.on(key, default);
        self.set(key, json!(n));
        n
    }
    /// O núcleo informou esta chave? Sem ela a tela diz que ainda não há dados, em vez de inventar.
    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }
    fn list(&self, key: &str) -> Vec<Value> {
        self.0.get(key).and_then(Value::as_array).map(|a| a.iter().take(MAX_LIST).cloned().collect()).unwrap_or_default()
    }
    /// Barras de `key`: `{"label","pct","detail"}`; percentual limitado a 0..=100, sem rótulo fica de fora.
    pub fn bars(&self, key: &str) -> Vec<BarData> {
        self.list(key)
            .iter()
            .filter(|b| !txt(b, "label").is_empty())
            .map(|b| BarData { label: txt(b, "label"), pct: b["pct"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0).round() as u8, detail: txt(b, "detail") })
            .collect()
    }
    /// Linhas de `key`: `{"title","desc","badge","tone"}` com `tone` em `ok`, `warn` ou outro (neutro).
    pub fn status(&self, key: &str) -> Vec<StatusData> {
        self.list(key)
            .iter()
            .filter(|r| !txt(r, "title").is_empty())
            .map(|r| StatusData {
                title: txt(r, "title"),
                desc: txt(r, "desc"),
                badge: txt(r, "badge"),
                tone: match r["tone"].as_str() {
                    Some("ok") => Tone::Ok,
                    Some("warn") => Tone::Warn,
                    _ => Tone::Plain,
                },
            })
            .collect()
    }
}

/// Todas as chaves de valor declaradas nas páginas.
pub fn keys() -> Vec<&'static str> {
    let mut out = vec![];
    for p in pages() {
        for s in p.sections {
            for i in s.items {
                match i {
                    Row { ctl: Switch(k, _) | Seg(k, _, _) | Text(k, _, _), .. } => out.push(*k),
                    Matrix(rows) => out.extend(rows.iter().flat_map(|r| r.1.iter().flatten().copied())),
                    _ => {}
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_pages_in_three_groups() {
        assert_eq!(pages().count(), 9);
        assert_eq!(GROUPS.len(), 3);
        assert!(pages().all(|p| !p.sections.is_empty()));
    }

    #[test]
    fn keys_are_unique() {
        let mut k = keys();
        let n = k.len();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), n, "chave repetida");
    }

    #[test]
    fn seg_defaults_are_valid() {
        for p in pages() {
            for s in p.sections {
                for i in s.items {
                    if let Row { ctl: Seg(k, opts, d), .. } = i {
                        assert!(*d < opts.len(), "{k}: padrão fora das opções");
                    }
                }
            }
        }
    }

    #[test]
    fn search_ignores_case_and_accents() {
        let ids = |q: &str| search(q).iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids("").len(), 9);
        assert_eq!(ids("MEMORIA")[0], "memoria");
        assert_eq!(ids("memória"), ids("memoria"));
        assert!(ids("charon").contains(&"voz"));
        assert!(ids("qwen").contains(&"modelos"));
        assert!(ids("xyzzy").is_empty());
    }

    #[test]
    fn uso_e_modelos_vem_do_nucleo() {
        let ids = |k: &str| {
            pages()
                .flat_map(|p| p.sections.iter().flat_map(|s| s.items.iter()))
                .any(|i| matches!(i, Bars(x, _) | Status(x, _) if *x == k))
        };
        for k in ["uso.apis", "uso.assinaturas", "modelos.ordem", "modelos.locais"] {
            assert!(ids(k), "{k} sem lugar na tela");
        }
        // nenhuma barra fixa sobrou em Uso
        assert!(page("uso").unwrap().sections.iter().all(|s| s.items.iter().all(|i| !matches!(i, Bar(..)))));
    }

    #[test]
    fn listas_do_nucleo_sao_lidas_com_cuidado() {
        let v = Values::from_init(&json!({"values":{
            "uso.apis":[{"label":"Groq","pct":140,"detail":"esgotada até 00:00"},{"label":"","pct":5},{"label":"Brave","pct":-3}],
            "modelos.ordem":[{"title":"1 · Gemini","desc":"Chave no cofre","badge":"ativo","tone":"ok"},{"title":"2 · Groq","badge":"esgotada","tone":"warn"},{"title":"3 · Cohere","tone":"x"}],
            "uso.assinaturas":[]
        }}));
        let b = v.bars("uso.apis");
        assert_eq!(b.len(), 2, "sem rótulo fica de fora");
        assert_eq!(b[0].pct, 100);
        assert_eq!(b[1].pct, 0);
        assert_eq!(b[1].detail, "");
        let s = v.status("modelos.ordem");
        assert_eq!(s.iter().map(|r| r.tone).collect::<Vec<_>>(), vec![Tone::Ok, Tone::Warn, Tone::Plain]);
        assert!(v.has("uso.assinaturas") && v.bars("uso.assinaturas").is_empty());
        assert!(!v.has("modelos.locais"));
        let muitos = Values::from_init(&json!({"values":{"uso.apis": (0..100).map(|i| json!({"label": format!("p{i}"), "pct": 1})).collect::<Vec<_>>()}}));
        assert_eq!(muitos.bars("uso.apis").len(), MAX_LIST);
    }

    #[test]
    fn values_follow_init_and_defaults() {
        let mut v = Values::from_init(&json!({"values":{"dnd":true,"scale":3,"name":"Antônio"}}));
        assert!(v.on("dnd", false));
        assert_eq!(v.pick("scale", 1), 3);
        assert_eq!(v.pick("density", 0), 0);
        assert_eq!(v.text("name"), "Antônio");
        assert!(!v.flip("dnd", false));
        assert!(!v.on("dnd", true));
    }
}
