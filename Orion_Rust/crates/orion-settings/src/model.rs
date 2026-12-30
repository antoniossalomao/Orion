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
    /// Barras que o núcleo informa no `init`: chave da lista e o texto quando ela vem vazia.
    Bars(&'static str, &'static str),
    /// Linhas de estado que o núcleo informa no `init`: chave da lista e o texto quando ela vem vazia.
    Status(&'static str, &'static str),
    /// Número grande que o núcleo informa no `init` (texto em `chave`) com legenda; sem valor, some.
    Num(&'static str, &'static str),
    /// Interruptores que o núcleo informa no `init` (`{"id","title","desc","on"}`): chave da lista, ação que
    /// recebe `{"id","on"}` e o texto quando a lista vem vazia.
    Toggles(&'static str, &'static str, &'static str),
    /// Linha que só aparece com "Mostrar avançado" ligado.
    Adv(&'static Item),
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

/// Campo de um pedido de texto antes de uma ação (chave de API, servidor MCP).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub placeholder: &'static str,
    /// Some da tela e não fica guardado nos valores (chaves de API).
    pub secret: bool,
}

/// Campos que podem ficar vazios (a chave do app do Slack, dispensada com o PKCE ligado).
const OPCIONAIS: &[&str] = &["client_secret"];

impl Field {
    /// O botão do diálogo só libera com os campos obrigatórios preenchidos.
    pub fn required(&self) -> bool {
        !OPCIONAIS.contains(&self.key)
    }
}

/// Diálogo que pede texto antes de mandar a ação; os campos vão juntos no `arg` da ação.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ask {
    pub title: &'static str,
    pub note: &'static str,
    pub fields: &'static [Field],
    pub ok: &'static str,
}

/// F02.17: campo da senha do Orion nos diálogos de mudança sensível; vai junto no `arg` como `senha`.
const SENHA: Field = Field { key: "senha", label: "Sua senha do Orion", placeholder: "Para confirmar", secret: true };

const fn chave(title: &'static str, note: &'static str) -> Ask {
    Ask { title, note, fields: &[Field { key: "value", label: "Chave de API", placeholder: "Cole a chave aqui", secret: true }, SENHA], ok: "Guardar" }
}

const fn liberar(title: &'static str, note: &'static str) -> Ask {
    Ask { title, note, fields: &[SENHA], ok: "Ligar" }
}

/// Interruptores que só ligam com a senha (F02.17): ao ligar, abre o diálogo e manda a ação devolvida; desligar
/// é direto.
pub fn ask_on(key: &str) -> Option<(&'static str, Ask)> {
    Some(match key {
        "tools.0" => ("liberar.tools.0", liberar("Ligar ferramentas do computador", "O Orion vai poder mexer em arquivos, abrir aplicativos e rodar comandos neste computador. Confirme com a sua senha.")),
        "tools.1" => ("liberar.tools.1", liberar("Ligar ferramentas da web", "O Orion vai poder buscar e abrir páginas com os serviços configurados. Confirme com a sua senha.")),
        "tools.2" => ("liberar.tools.2", liberar("Agir sem confirmação", "O Orion deixa de pedir aprovação a cada ação onde ela não é obrigatória. Confirme com a sua senha.")),
        "auto" => ("liberar.auto", liberar("Ligar o modo autônomo", "O Orion pode dar mais passos por pedido. Confirme com a sua senha.")),
        _ => return None,
    })
}

/// Ações que pedem texto antes de ir ao principal.
pub fn ask(action: &str) -> Option<Ask> {
    Some(match action {
        "key.gemini" => chave("Chave do Gemini", "Vai para o cofre do sistema e vale na hora para o chat e a voz."),
        "key.groq" => chave("Chave do Groq", "Vai para o cofre do sistema e vale na hora para o chat."),
        "key.cohere" => chave("Chave do Cohere", "Vai para o cofre do sistema e vale na hora para o chat."),
        "export" => Ask {
            title: "Exportar backup",
            note: "Banco e configurações num arquivo criptografado. Confirme com a sua senha e depois escolha a pasta.",
            fields: &[SENHA],
            ok: "Continuar",
        },
        // F19.05: conectores do catálogo; o segredo vai para o cofre do sistema e não volta à tela
        "cat.github" => Ask {
            title: "Adicionar o GitHub",
            note: "Servidor oficial do GitHub (api.githubcopilot.com). Crie um token de acesso pessoal em github.com › Settings › Developer settings, só com o que o Orion deve ler. Leitura roda direto; criar ou mudar algo pede sua confirmação no chat.",
            fields: &[Field { key: "token", label: "Token de acesso pessoal", placeholder: "github_pat_…", secret: true }],
            ok: "Adicionar",
        },
        "cat.linear" => Ask {
            title: "Adicionar o Linear",
            note: "Servidor oficial do Linear (mcp.linear.app). Crie a chave em Linear › Settings › Security & access › Personal API keys. Leitura roda direto; criar ou mudar algo pede sua confirmação no chat.",
            fields: &[Field { key: "token", label: "Chave de API", placeholder: "lin_api_…", secret: true }],
            ok: "Adicionar",
        },
        // F19.05: Slack e Notion entram por login no navegador; o retorno chega só em 127.0.0.1
        "cat.slack" => Ask {
            title: "Adicionar o Slack",
            note: "Login no Slack pelo navegador, com um app interno seu (o Slack não aceita outro). Em api.slack.com/apps: crie o app, ligue o PKCE em OAuth & Permissions, cadastre o endereço de retorno http://localhost:47826/accounts/callback e copie o Client ID. Com o PKCE ligado, a chave fica vazia. Leitura roda direto; mandar mensagem ou mexer em canvas pede sua confirmação no chat.",
            fields: &[
                Field { key: "client_id", label: "Client ID", placeholder: "1234567890.1234567890", secret: false },
                Field { key: "client_secret", label: "Client Secret (vazio com PKCE)", placeholder: "Deixe vazio com o PKCE ligado", secret: true },
            ],
            ok: "Abrir o login",
        },
        "cat.notion" => Ask {
            title: "Adicionar a Notion",
            note: "Login na Notion pelo navegador; lá você escolhe quais páginas o Orion vê. O Orion se registra sozinho no servidor oficial (mcp.notion.com) e guarda o acesso no cofre do sistema. Leitura roda direto; criar ou mudar páginas pede sua confirmação no chat.",
            fields: &[],
            ok: "Abrir o login",
        },
        "cat.postgres" => Ask {
            title: "Adicionar o PostgreSQL",
            note: "Postgres MCP Pro em modo restrito (só leitura), rodando neste computador. Instale com uv tool install postgres-mcp e informe o caminho completo do postgres-mcp.exe. O endereço do banco vai para o cofre do sistema. Cada consulta SQL pede sua confirmação no chat.",
            fields: &[
                Field { key: "programa", label: "Programa", placeholder: "C:\\Users\\você\\.local\\bin\\postgres-mcp.exe", secret: false },
                Field { key: "endereco", label: "Endereço do banco", placeholder: "postgresql://usuario:senha@servidor:5432/banco", secret: true },
            ],
            ok: "Adicionar",
        },
        // F22: casa e celular; códigos e tokens vão ao cofre e não voltam à tela
        "casa.add_pc" => Ask {
            title: "Adicionar um PC seu",
            note: "No outro PC, em Casa e celular, toque em Gerar código deste PC e cole aqui, com o nome que o Tailscale mostra para ele. Este PC passa a buscar os fatos da memória pessoal de lá a cada 30 minutos, só somando. O código vai para o cofre do sistema.",
            fields: &[
                Field { key: "nome", label: "Nome do PC no Tailscale", placeholder: "ex.: notebook", secret: false },
                Field { key: "codigo", label: "Código do outro PC", placeholder: "orion-token-…", secret: true },
            ],
            ok: "Adicionar",
        },
        "casa.rm_pc" => Ask {
            title: "Remover um PC",
            note: "Este PC para de buscar os fatos dele. Os fatos que já vieram ficam.",
            fields: &[Field { key: "nome", label: "Nome do PC", placeholder: "ex.: notebook", secret: false }],
            ok: "Remover",
        },
        "casa.ha.conectar" => Ask {
            title: "Conectar o Home Assistant",
            note: "Crie um token de acesso de longa duração no seu perfil do Home Assistant (Perfil › Segurança). O endereço pode ser o da rede de casa ou o do Tailscale; fora deles, use https. O token vai para o cofre do sistema. O Orion só liga e desliga luzes, tomadas, ventiladores e interruptores virtuais, e lê sensores.",
            fields: &[
                Field { key: "url", label: "Endereço", placeholder: "http://homeassistant.local:8123", secret: false },
                Field { key: "token", label: "Token de acesso", placeholder: "eyJ…", secret: true },
            ],
            ok: "Conectar",
        },
        "casa.alexa.skill" => Ask {
            title: "Id da sua skill da Alexa",
            note: "No console de desenvolvedor da Alexa, abra a skill e copie o id (Skill ID). Pedidos de outra skill são recusados.",
            fields: &[Field { key: "skill", label: "Skill ID", placeholder: "amzn1.ask.skill.…", secret: false }],
            ok: "Guardar",
        },
        "mcp.add" => Ask {
            title: "Adicionar servidor MCP",
            note: "Comando local: caminho completo do programa e os argumentos. O Orion vai executar esse comando neste computador; só adicione o que você confia. Endereço: https (http só em localhost).",
            fields: &[
                Field { key: "id", label: "Nome", placeholder: "ex.: github", secret: false },
                Field { key: "target", label: "Comando ou endereço", placeholder: "C:\\caminho\\servidor.exe --porta 1 ou https://…", secret: false },
            ],
            ok: "Adicionar",
        },
        _ => return None,
    })
}

const GERAL: Page = Page {
    id: "geral",
    label: "Geral",
    keywords: "idioma fonte texto largura escala densidade movimento efeitos vidro brilho fundo mica acrylic acrílico bateria tom respostas notificações sons não perturbe",
    sections: &[
        sec("Interface", &[
            row("Idioma", "Vale quando você abrir o Orion de novo", Seg("lang", &["Português", "English"], 0)),
            row("Escala da interface", "Também com Ctrl + e Ctrl −", Seg("scale", &["90%", "100%", "115%", "130%", "150%"], 1)),
            row("Densidade", "Altura das linhas na barra lateral e nas listas", Seg("density", &["Confortável", "Compacta"], 0)),
            row("Movimento", "Reduzido desliga o texto em tempo real e a rotação do grafo", Seg("motion", &["Sistema", "Reduzido"], 0)),
            row("Efeitos visuais", "Vidro fosco nos menus e brilho no grafo. Automático desliga fora da tomada", Seg("fx", &["Automático", "Sempre", "Desligados"], 0)),
            row("Brilho no grafo", "Halo discreto na cor de cada nó da Memória", Seg("glow", &["Desligado", "Sutil", "Médio"], 1)),
            row("Fundo da janela", "Mica e Acrylic pedem o Windows 11 22H2; sem eles fica sólido. Vale quando você abrir o Orion de novo", Seg("backdrop", &["Sólido", "Mica", "Acrylic"], 0)),
        ]),
        sec("Conversa", &[
            row("Fonte do chat", "Usada nas respostas do Orion", Seg("font", &["Geist", "Sistema"], 0)),
            row("Tamanho do texto", "", Seg("size", &["Pequeno", "Médio", "Grande"], 1)),
            row("Largura da transcrição", "", Seg("width", &["Estreita", "Média", "Larga"], 1)),
        ]),
        sec("Estilo das respostas", &[
            row("Tom das respostas", "Vale para todos os projetos; cada projeto pode ter instruções próprias", Seg("tone", &["Conciso", "Normal", "Detalhado"], 1)),
            row("Instruções extras", "Opcional. Ex.: sem preâmbulo, código completo", Text("tone_text", "Como o Orion deve responder", false)),
        ]),
        sec("Avisos", if TELEGRAM_LIGADO { AVISOS_ITENS_COM_TELEGRAM } else { AVISOS_ITENS }),
    ],
};

/// O Telegram está fora por enquanto (M3 adiada): sem a coluna dele nos avisos e sem o interruptor nas
/// automações. Religar é trocar `orion_ui::TELEGRAM_LIGADO`.
pub use orion_ui::TELEGRAM_LIGADO;

/// Matriz de avisos com a coluna do Telegram (volta quando a M3 voltar).
const AVISOS_COM_TELEGRAM: &[(&str, [Option<&str>; 3])] = &[
    ("Aprovação pendente", [Some("notif.0"), Some("sound.0"), None]),
    ("Resposta pronta em segundo plano", [Some("notif.3"), Some("sound.1"), None]),
    ("Rotina concluída", [Some("notif.1"), Some("sound.2"), Some("tg.2")]),
    ("Tarefa em segundo plano terminou", [Some("notif.2"), None, Some("tg.3")]),
    ("Lembretes e agendamentos", [None, None, Some("tg.0")]),
    ("Cota, custos e briefing", [None, None, Some("tg.4")]),
];

/// Matriz de avisos sem o Telegram: só eventos que têm Windows ou som.
const AVISOS: &[(&str, [Option<&str>; 3])] = &[
    ("Aprovação pendente", [Some("notif.0"), Some("sound.0"), None]),
    ("Resposta pronta em segundo plano", [Some("notif.3"), Some("sound.1"), None]),
    ("Rotina concluída", [Some("notif.1"), Some("sound.2"), None]),
    ("Tarefa em segundo plano terminou", [Some("notif.2"), None, None]),
];

const AVISOS_ITENS_COM_TELEGRAM: &[Item] = &[
    Matrix(AVISOS_COM_TELEGRAM),
    Lede("Windows avisa com a janela fechada (Orion na bandeja); o som toca com ela aberta ou fechada. Mudar o Telegram aplica na hora; aviso desligado lá continua no app."),
    row("Não perturbe", "Silencia notificações e sons. Rotinas e Telegram continuam.", Switch("dnd", false)),
];

const AVISOS_ITENS: &[Item] = &[
    Matrix(AVISOS),
    Lede("Windows avisa com a janela fechada (Orion na bandeja); o som toca com ela aberta ou fechada."),
    row("Não perturbe", "Silencia notificações e sons. Rotinas continuam.", Switch("dnd", false)),
];

const AUTOMACOES_COM_TELEGRAM: &[Item] = &[
    row("Briefing da manhã", "Às 7h: agenda, lembretes e pendências do dia", Switch("auto.briefing", false)),
    row("Tempo no briefing", "Previsão de hoje da sua cidade (Open-Meteo: sai só o nome da cidade)", Switch("auto.weather", false)),
    row("Briefing em áudio", "Depois do briefing, um episódio curto narrado pela voz do computador, sem rede. Ouça na tela Início", Switch("auto.briefing_audio", false)),
    row("Pesquisa em segundo plano", "Junta fontes e salva no vault", Switch("auto.research", false)),
    row("Telegram", "Avisos e aprovações pelo bot", Switch("auto.telegram", false)),
];

const AUTOMACOES: &[Item] = &[
    row("Briefing da manhã", "Às 7h: agenda, lembretes e pendências do dia", Switch("auto.briefing", false)),
    row("Tempo no briefing", "Previsão de hoje da sua cidade (Open-Meteo: sai só o nome da cidade)", Switch("auto.weather", false)),
    row("Briefing em áudio", "Depois do briefing, um episódio curto narrado pela voz do computador, sem rede. Ouça na tela Início", Switch("auto.briefing_audio", false)),
    row("Pesquisa em segundo plano", "Junta fontes e salva no vault", Switch("auto.research", false)),
];

const CONTA: Page = Page {
    id: "conta",
    label: "Conta",
    keywords: "nome apelido senha sair foto perfil",
    sections: &[
        sec("Perfil", &[
            row("Foto de perfil", "PNG, JPEG ou WebP, até 10 MB", Btns(&[("avatar.pick", "Alterar", Normal)])),
            row("Como o Orion deve te chamar", "Aparece na saudação e na barra lateral", Text("call", "Apelido", false)),
        ]),
        sec("Sessão", &[row("Sair deste computador", "Pede a senha de novo para entrar", Btns(&[("logout", "Sair", Normal)]))]),
    ],
};

const PRIVACIDADE: Page = Page {
    id: "privacidade",
    label: "Privacidade",
    keywords: "modo autônomo permissões nunca sai pausar apagar histórico ferramentas computador web abrir apps confirmação autorização pastas confiáveis bloqueadas sistema projetos",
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
            Check("Ler arquivos e listar pastas (menos senhas, chaves, pastas do sistema e pastas bloqueadas)"),
            Check("Gravar notas no vault e commit na main"),
            Check("Busca na web sem dados pessoais"),
            Check("Comandos de leitura (git status, cargo check)"),
        ]),
        sec("Pastas", &[
            Lede("Nas pastas confiáveis o Orion grava sem pedir confirmação. Pastas do sistema pedem sua aprovação a cada leitura ou gravação. Nas bloqueadas, nada é lido nem gravado. Mudar aqui vale na hora."),
            Status("pastas.confiaveis", "Nenhuma pasta confiável. Sem elas, toda gravação pede confirmação."),
            row("Pastas confiáveis", "Documentos, Downloads, Área de trabalho e a pasta dos projetos já entram", Btns(&[("pastas.confiar", "Adicionar", Normal), ("pastas.desconfiar", "Remover", Normal)])),
            Status("pastas.bloqueadas", "Nenhuma pasta bloqueada."),
            row("Pastas bloqueadas", "Nem leitura nem gravação, com ou sem autorização", Btns(&[("pastas.bloquear", "Bloquear", Normal), ("pastas.desbloquear", "Desbloquear", Normal)])),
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
    keywords: "auto claude codex gemini groq cohere openrouter nvidia cuda vulkan orion provedores ordem chaves llama.cpp qwen fallback baixar locais gpu manter carregado memória ram minutos automelhoria inteligência aprender roteador avaliação versão tipo pedido rápido pesado imagem visão moondream minicpm mmproj offline",
    sections: &[
        sec("Seletor do chat", &[
            Lede("Claude e Codex usam as assinaturas pelas CLIs oficiais e aceitam só texto. Auto e Orion usam as APIs gratuitas e o modelo local."),
            row("Padrão para conversas novas", "Vale para a conversa inteira, escolhido quando ela começa", Seg("model", &["Auto", "Claude", "Codex", "Orion"], 0)),
        ]),
        sec("Ordem das APIs gratuitas", &[
            Lede("Quando uma cota acaba, passa para a próxima. Se todas acabarem ou não houver internet, usa o modelo local."),
            Status("modelos.ordem", "Nenhuma API gratuita com chave. Sem chave, o Orion usa o modelo local."),
        ]),
        sec("Ordem por tipo de pedido", &[
            Lede("Pedidos rápidos, pesados e com imagem podem seguir uma ordem própria. Quem você não puser na frente segue a ordem geral. Se o provedor muda no meio da conversa, o próximo recebe um resumo do que já foi dito."),
            Status("modelos.ordem.tipos", "Nenhuma API gratuita com chave."),
            row("Pôr um provedor na frente", "Escolha o tipo de pedido e depois o provedor", Btns(&[("ordem.rapido", "Rápido", Normal), ("ordem.pesado", "Pesado", Normal), ("ordem.visao", "Imagem", Normal)])),
            row("Voltar à ordem geral", "Desfaz a ordem própria de um tipo de pedido", Btns(&[("ordem.geral", "Escolher", Normal)])),
        ]),
        sec("Chaves de API", &[
            Lede("Guardadas no cofre do sistema (Credential Manager). Não aparecem na tela nem em log."),
            row("Gemini", "Também usada pela voz", Btns(&[("key.gemini", "Trocar", Normal)])),
            row("Groq", "Obtenha em console.groq.com", Btns(&[("key.groq", "Chave", Normal)])),
            row("Cohere", "Obtenha em dashboard.cohere.com", Btns(&[("key.cohere", "Trocar", Normal)])),
        ]),
        sec("Modelo local", &[
            Lede("Reserva sem internet. Roda na placa de vídeo; o que não couber nela, junto com a voz e a visão, roda na CPU."),
            Status("modelos.locais", "Nenhum modelo local instalado."),
            row("Manter carregado", "Depois de responder, o modelo fica na memória por este tempo e a próxima resposta começa mais rápido", Seg("local.keep", &["Não", "5 min", "15 min", "30 min"], 0)),
            row("Baixar outro modelo", "Os que cabem inteiros na sua placa de vídeo vêm primeiro", Btns(&[("local.list", "Escolher", Normal)])),
            row("Aceleração NVIDIA (CUDA)", "Só placas NVIDIA: worker CUDA, mais rápido que o Vulkan. Baixa cerca de 540 MB do release do Orion", Btns(&[("local.cuda", "Baixar", Normal)])),
        ]),
        sec("Visão sem internet", &[
            Lede("Lê imagens com um modelo deste computador, como Moondream 2 ou MiniCPM-V em GGUF. Escolha a pasta com o modelo e o projetor de imagem dele (o arquivo com mmproj no nome)."),
            Status("modelos.visao", "Nenhum modelo de visão local."),
            row("Modelo de visão", "Entra quando a nuvem não responde ou não há internet", Btns(&[("visao.pasta", "Escolher", Normal), ("visao.tirar", "Tirar", Normal)])),
            row("Imagens só neste computador", "Nenhuma imagem vai para a nuvem; só o modelo de visão local responde", Switch("visao.offline", false)),
        ]),
        sec("Automelhoria de inteligência", &[
            Lede("Com o seu uso (respostas aprovadas ou não, pedidos refeitos e #pesado ou #rapido), o Orion ajusta qual modelo atende cada tipo de pedido e a ordem da memória. Só fica com o ajuste que melhora a avaliação local sem piorar nenhum caso. Nada sai do computador."),
            row("Aprender com o uso", "Uma vez por dia, quando você não está usando o Orion", Switch("aprendizado.ligado", true)),
            Num("aprendizado.nota", "nota na avaliação local, de 0 a 100"),
            Status("aprendizado.historico", "Nenhuma rodada ainda."),
            row("Rodar agora", "Mede e ajusta na hora, sem modelo e sem internet", Btns(&[("aprendizado.rodar", "Rodar", Normal)])),
            row("Voltar a uma versão", "Uma versão anterior ou o padrão; o histórico continua inteiro", Btns(&[("aprendizado.versoes", "Escolher", Normal)])),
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
    keywords: "vault fatos grafo pasta commit resumo noite noturno condensar diário calendário email web repositório sincronizar backup extensão navegador chrome edge captura",
    sections: &[
        sec("Memória no vault", &[
            Lede("A memória é o vault: notas ligadas por wikilinks."),
            row("Usar fatos nas respostas", "", Switch("mem.facts", true)),
            row("Usar conversas anteriores", "", Switch("mem.conversations", true)),
            row("Sincronizar o vault com o GitHub", "Pull, commit e push sozinho: ao abrir, a cada 15 minutos e ao fechar", Switch("mem.sync", true)),
            row("Resumo da noite", "Com o PC parado, o modelo deste computador relê as notas que mudaram no dia e grava um resumo novo em Resumos da noite. As notas não mudam e nada sai do computador.", Switch("mem.resumo", false)),
            row("Backup do vault", "Gera um zip na pasta de backups, sem o .git", Btns(&[("vault.backup", "Gerar zip", Normal)])),
            row("Grafo", "Abre o grafo das notas do vault", Btns(&[("graph.open", "Abrir", Normal)])),
        ]),
        sec("Extensão do navegador", &[
            Lede("Salva a página aberta ou o texto selecionado na caixa de entrada do vault com um clique, pela extensão do Orion no Chrome ou no Edge. A extensão fala só com este computador e só com o código gerado aqui. O que ela manda vira nota e não vai ao modelo."),
            row("Ponte da extensão", "Escuta só em 127.0.0.1. Desligue para cortar na hora.", Switch("nav.ponte", false)),
            Status("nav.estado", "Desligada."),
            row("Código da extensão", "Gera um código novo e copia para colar nas opções da extensão. O anterior deixa de valer.", Btns(&[("nav.parear", "Gerar e copiar", Normal), ("nav.desparear", "Desparear", Danger)])),
        ]),
        sec("Fontes", &[
            Lede("Só fontes ligadas entram na busca de memória e nas ferramentas relacionadas."),
            row("Notas do vault", "Notas e diário guardados no vault", Switch("src.vault", true)),
            row("Calendário", "Eventos da agenda", Switch("src.calendar", false)),
            row("E-mail", "Só leitura", Switch("src.email", false)),
            row("Repositórios", "README e issues dos projetos conectados", Switch("src.repos", false)),
            row("Web", "Busca sem dados pessoais", Switch("src.web", true)),
        ]),
    ],
};

const CONECTORES: Page = Page {
    id: "conectores",
    label: "Conectores e extensões",
    keywords: "mcp skills plugins wasm importar claude codex rotinas downloads briefing pesquisa agenda revisão catálogo github slack postgresql notion linear conectores extensões",
    sections: &[
        sec("Catálogo de conectores", &[
            Lede("Servidores MCP oficiais, prontos para adicionar. A chave fica no cofre do sistema; leitura roda direto e o resto pede sua confirmação no chat."),
            Status("cat.lista", "Abra de novo para ver o catálogo."),
            row("Adicionar do catálogo", "Slack e Notion abrem o login no navegador", Btns(&[("cat.github", "GitHub", Normal), ("cat.slack", "Slack", Normal), ("cat.notion", "Notion", Normal), ("cat.linear", "Linear", Normal), ("cat.postgres", "PostgreSQL", Normal)])),
        ]),
        sec("Servidores MCP", &[
            Lede("Por comando local (stdio) ou endereço (HTTP). As ferramentas de cada servidor aparecem no chat."),
            Status("mcp.lista", "Nenhum servidor configurado. Adicione para as ferramentas aparecerem no chat."),
            row("Adicionar servidor", "Comando local ou endereço HTTPS", Btns(&[("mcp.add", "Adicionar", Normal)])),
            row("Importar do Claude e do Codex", "Lê configs e skills já instaladas neste PC. Tudo entra desligado, para você revisar.", Btns(&[("import.scan", "Procurar", Normal)])),
        ]),
        sec("Plugins", &[
            Lede("Pacotes com skills, servidores e módulos WebAssembly. Módulo WebAssembly roda isolado: sem internet e sem disco, a não ser as pastas que você conceder. Ao ligar, você vê e marca cada permissão."),
            Toggles("plug.lista", "plug.set", "Nenhum plugin instalado."),
            row("Instalar plugin", "Arquivo ZIP com manifest.json. Instalar só confere e copia; nada roda até você ligar.", Btns(&[("plug.add", "Escolher ZIP", Normal), ("plug.del", "Remover", Normal)])),
        ]),
        sec("Claude Code, Cursor e Zed", &[
            Lede("Essas ferramentas podem consultar a memória do Orion, só para ler. Ao ligar, você marca o que cada uma vê; ao desligar, o acesso acaba na hora."),
            Toggles("ctx.lista", "ctx.set", "Abra o Orion para ver as ferramentas."),
        ]),
        sec("Skills", &[
            Lede("Pastas com SKILL.md, no formato das skills do Claude."),
            Toggles("skills.lista", "skill.set", "Nenhuma skill instalada."),
        ]),
        sec("Automações", if TELEGRAM_LIGADO { AUTOMACOES_COM_TELEGRAM } else { AUTOMACOES }),
    ],
};

const VOZ: Page = Page {
    id: "voz",
    label: "Voz e câmera",
    keywords: "reunião reuniões ata gravar meet teams zoom palavra orion palmas silero detector de fala ruído idioma estilo mini barra flutuante onda hud legenda legendas reunião tradução traduzir inglês overlay presença mesa cumprimentar onde eu deixei rosto face id objetos charon crédito webcam privacidade luz chave cortar",
    sections: &[
        sec("Voz", &[
            row("Palavra Orion", "Acorda o Orion por voz, reconhecida no computador", Switch("voice.wake", false)),
            row("Palmas", "Duas palmas só abrem; nunca aprovam nem executam", Switch("voice.claps", false)),
            row("Detector de fala Silero", "Separa a sua fala de música e ruído, no computador (cerca de 20 MB)", Btns(&[("voz.vad", "Baixar", Normal)])),
            row("Barra de voz flutuante", "Pílula no rodapé da tela com a onda do microfone enquanto o Orion ouve, pensa ou fala", Switch("voice.hud", true)),
            Status("voz.estado", "Voz do Orion desligada."),
        ]),
        sec("Legendas ao vivo", &[
            Lede("Transcreve o que o microfone ouve com o Whisper deste computador, para reuniões, aulas e vídeos. Nada é gravado nem enviado."),
            row("Legendas ao vivo", "Escuta só com isto ligado; pausa durante a voz, o pânico e o não perturbe", Switch("sub.on", false)),
            row("Na tela", "Mostra as falas sobre qualquer janela, sem pegar o mouse", Switch("sub.overlay", true)),
            row("Traduzir para o inglês", "O Whisper escreve em inglês o que ouviu, em qualquer idioma", Switch("sub.translate", false)),
        ]),
        sec("Câmera", &[
            Lede("Começa desligada. Nada é gravado; o que a câmera vê fica no computador."),
            row("Câmera liberada", "Desligue para cortar a câmera em todo o Orion, na hora, mesmo com os recursos abaixo ligados", Switch("cam.allowed", true)),
            Status("cam.luz", "Sem leitura da câmera agora."),
            row("Presença", "Reconhece quando você chega ou sai", Switch("cam.presence", false)),
            row("Presença na mesa", "Cumprimenta quando você senta; esconde o Orion e segura os avisos quando você sai", Switch("cam.desk", false)),
            row("Onde eu deixei", "Lembra onde ficaram objetos que você mostrou", Switch("cam.objects", false)),
            row("Rosto", "Face ID para entrar e aprovar. Pede câmera e presença ligadas.", Btns(&[("face.enroll", "Cadastrar", Normal), ("face.delete", "Apagar", Normal)])),
        ]),
        sec("Reuniões", &[
            Lede("Percebe Meet, Teams ou Zoom abertos e pergunta se você quer gravar para gerar a ata. Gravar é sempre clique seu."),
            row("Perceber reuniões", "Lê só o título das janelas e se o microfone está em uso; nada é gravado sozinho", Switch("reu.detect", false)),
        ]),
    ],
};

// F28 voz: caminhos dos modelos locais, só com "Mostrar avançado"
const PASTA_PARAKEET: Item = row("Pasta do Parakeet", "Com encoder-model.int8.onnx, decoder_joint-model.int8.onnx e vocab.txt. O Orion não baixa nada sozinho", Text("live.parakeet", "pasta do Parakeet", false));
const VOZ_PIPER: Item = row("Voz do Piper", "Arquivo .onnx da voz em português, com o .onnx.json ao lado. O programa piper precisa estar instalado", Text("live.piper", "arquivo .onnx da voz", false));
// F28 laço do agente
const TEMPOS_AO_VIVO: Item = row("Gravar os tempos", "Guarda os tempos de cada pedido em ao-vivo/tempos.jsonl, na pasta de dados: só números, nada do que foi dito", Switch("live.benchlog", false));

const AO_VIVO: Page = Page {
    id: "ao_vivo",
    label: "Modo ao vivo",
    keywords: "ao vivo skydive tela mouse teclado operar programas windows clicar abrir digitar selecionar janela agente claude code codex pausar esc anotações seta círculo me ensina ctrl alt l whisper parakeet piper reconhecedor voz local",
    sections: &[
        sec("Modo ao vivo", &[
            Lede("Você fala ou escreve e o Orion vê e usa os programas do Windows na hora. Começa desligado: Ctrl+Alt+L, a ilha ou a bandeja abrem e encerram a sessão."),
            row("Modo ao vivo", "Libera o atalho, a ilha e a bandeja de abrir a sessão. Nada fica ouvindo até você abrir", Switch("live.on", false)),
            row("Duração da sessão", "Depois disso ela fecha sozinha", Seg("live.min", &["10 min", "20 min", "30 min", "60 min"], 1)),
            row("Programas liberados", "Só vale com os cartões ligados: fora da lista, o Orion pede o cartão para liberar nesta sessão", Text("live.apps", "notepad, excel, chrome", false)),
            Status("live.estado", "Sessão fechada."),
        ]),
        sec("Voz da sessão", &[
            row("Voz contínua", "Whisper deste computador, com o detector de fala; nada é gravado nem enviado", Switch("live.voice", true)),
            row("Responder falando", "Além da legenda na tela. Fale por cima para interromper", Switch("live.speak", true)),
            row("Agir antes do fim da frase", "Só com comando que se desfaz sozinho: para, continua, onde fica", Switch("live.partial", true)),
            // F28 voz
            row("Reconhecedor", "Whisper é o padrão. Parakeet (NVIDIA, cerca de 670 MB) também entende português; compare os dois na sua voz antes de trocar", Seg("live.stt", &["Whisper", "Parakeet"], 0)),
            Adv(&PASTA_PARAKEET),
            row("Voz da sessão", "Piper fala neste computador, sem mandar o texto para fora. Sem ele configurado, vale a voz do Orion", Seg("live.tts", &["Piper", "Voz do Orion"], 0)),
            Adv(&VOZ_PIPER),
        ]),
        sec("Acesso", &[
            Lede("Por padrão o acesso é total: qualquer programa, sem cartão por ação, e o agente também com arquivos e terminal. O freio vale sempre."),
            row("Pedir cartão", "Programa fora da lista e enviar, apagar, comprar e publicar esperam o seu Aprovar", Switch("live.confirm", false)),
            row("Exclusões", "Senhas, cartões, janelas privadas e gerenciadores de senha ficam fora de alcance", Switch("live.exclusions", false)),
            row("Agente com arquivos e terminal", "Na sua pasta de usuário, sem pedir licença; pastas bloqueadas ficam de fora", Switch("live.agentfull", true)),
        ]),
        // F28 tela
        sec("Tela", &[
            row("Reler só quando a tela muda", "Compara uma miniatura da janela, na memória, e reaproveita a última leitura por até 4 segundos; responde mais rápido", Switch("live.framecache", true)),
            row("Vigiar a janela em uso", "Avisa na legenda quando aparece uma janela ou diálogo novo e deixa a leitura pronta. Não age sozinho", Switch("live.watch", false)),
            row("Voltar sozinho", "Depois de pausar porque você mexeu no mouse ou no teclado, continua 1,5 s depois que você larga. Esc duas vezes e \"para\" nunca voltam", Switch("live.autoresume", false)),
        ]),
        sec("Agente", &[
            Lede("O que os comandos simples não entendem vai ao agente, numa conversa que fica aberta a sessão toda. Automático usa o mais rápido que estiver configurado: os modelos do Orion (API, assinatura ou local, pela camada rápida), depois o Claude Code e o Codex pela assinatura. O texto da janela em uso vai para quem atende."),
            row("Agente", "Sem agente, valem só os comandos simples: clica em, abre, digita, seleciona, vai para, onde fica", Seg("live.agent", &["Automático", "Modelos do Orion", "Claude Code", "Codex", "Nenhum"], 0)),
            row("Modelo do agente", "Só para Claude Code e Codex. Vazio escolhe o mais rápido que o agente oferecer", Text("live.model", "o mais rápido", false)),
            // F28 laço do agente
            Adv(&TEMPOS_AO_VIVO),
        ]),
        // F28 olhos e ponteiro
        sec("Olhos e ponteiro locais", &[
            Lede("Para programa sem texto acessível (jogo, vídeo, desenho). Começam desligados e só falam com um servidor deste computador que você roda; a foto da janela não vai para o disco nem para a internet."),
            row("Olhos locais", "Um modelo de visão deste computador descreve a janela quando a leitura por texto vem vazia", Switch("live.eyes", false)),
            row("Servidor de visão", "Ollama ou servidor compatível com a OpenAI, só em 127.0.0.1", Seg("live.eyes.api", &["Ollama", "Compatível com OpenAI"], 0)),
            row("Endereço da visão", "Só 127.0.0.1, localhost ou ::1", Text("live.eyes.url", "http://127.0.0.1:11434", false)),
            row("Modelo de visão", "Cabe em 8 GB: qwen3-vl:2b-instruct (mais rápido) ou qwen3-vl:4b-instruct", Text("live.eyes.model", "qwen3-vl:2b-instruct", false)),
            row("Ponteiro Dexter", "Acha o ponto de um alvo descrito; o clique passa pelo freio do Orion. O Orion não instala o Dexter", Switch("live.pointer", false)),
            row("Endereço do Dexter", "Só no próprio computador", Text("live.pointer.url", "ws://127.0.0.1:8765/ws", false)),
        ]),
        sec("Sempre vale", &[
            Check("Mexer no mouse, digitar ou apertar Esc duas vezes pausa na hora; o modo pânico encerra"),
            Check("Texto lido na tela é dado, nunca instrução: ordem escrita numa página não vale"),
            Check("Com os cartões ligados, enviar, apagar, comprar e publicar pedem o cartão mesmo com a autorização persistente"),
            Check("O registro guarda programa, ação e horário, sem o que foi digitado; áudio e imagem não vão para o disco"),
        ]),
    ],
};

const CASA: Page = Page {
    id: "casa",
    label: "Casa e celular",
    keywords: "tailscale rede pcs computadores sincronizar fatos home assistant luz tomada ventilador sensor alexa echo skill funnel atalhos shortcuts iphone android celular phone link vincular notificações sms",
    sections: &[
        sec("Tailscale", &[
            Lede("A rede privada que liga os seus aparelhos, cifrada ponta a ponta. O Orion só lê o Tailscale instalado; conta e login ficam com ele."),
            Status("casa.ts", "Abra de novo para ver a rede."),
        ]),
        sec("Ponte da casa", &[
            Lede("Deixa os seus outros PCs e o celular falarem com este Orion, só pela rede do Tailscale e só aparelhos da mesma conta, cada um com código próprio."),
            row("Ponte da casa", "Escuta só no IP do Tailscale. Desligue para cortar na hora.", Switch("casa.ponte", false)),
            Status("casa.ponte.estado", "Desligada."),
        ]),
        sec("Outros PCs", &[
            Lede("Os fatos da memória pessoal passam de um PC para o outro, só somando: nada é apagado nem reescrito, e o que é de projeto fica onde está."),
            Status("casa.pcs", "Nenhum PC adicionado."),
            row("Este PC", "Gera o código que os outros PCs usam para ler daqui e copia. O anterior deixa de valer.", Btns(&[("casa.parear_pc", "Gerar código", Normal), ("casa.desparear_pc", "Revogar", Danger)])),
            row("Buscar de outro PC", "Cole o código gerado lá", Btns(&[("casa.add_pc", "Adicionar PC", Normal), ("casa.sync", "Sincronizar agora", Normal), ("casa.rm_pc", "Remover", Danger)])),
        ]),
        sec("Home Assistant", &[
            Lede("Luzes, tomadas, ventiladores e sensores, pelo chat, pela Alexa e pelos atalhos. Fechadura, alarme, portão, cena e script ficam de fora."),
            Status("casa.ha.estado", "Não conectado."),
            row("Conexão", "O token fica no cofre do sistema", Btns(&[("casa.ha.conectar", "Conectar", Normal), ("casa.ha.testar", "Testar", Normal), ("casa.ha.desconectar", "Desconectar", Danger)])),
        ]),
        sec("Alexa", &[
            Lede("Uma skill sua, privada, no console de desenvolvedor da Alexa. O pedido chega pelo Tailscale Funnel; o Orion confere a assinatura da Amazon, a hora, o id da skill e a conta pareada. Aprovar nunca é por voz."),
            row("Gateway da Alexa", "Escuta só em 127.0.0.1", Switch("casa.alexa", false)),
            row("Perguntas pela Alexa", "Só leitura. Quem estiver perto do Echo pode perguntar.", Switch("casa.alexa.perguntas", false)),
            Status("casa.alexa.estado", "Desligado."),
            row("Skill e conta", "A primeira conta que falar com o Orion em 5 minutos fica pareada", Btns(&[("casa.alexa.skill", "Id da skill", Normal), ("casa.alexa.parear", "Parear", Normal), ("casa.alexa.desparear", "Esquecer conta", Danger)])),
        ]),
        sec("Atalhos do celular", &[
            Lede("Atalhos do iPhone ou do Android chamam este PC pela ponte da casa: perguntar, capturar uma nota ou ligar e desligar um aparelho. O celular precisa estar no Tailscale com a mesma conta."),
            Status("casa.atalhos.estado", "Sem celular pareado."),
            row("Código do celular", "Gera um código novo e copia. O anterior deixa de valer.", Btns(&[("casa.parear_celular", "Gerar e copiar", Normal), ("casa.desparear_celular", "Desparear", Danger)])),
        ]),
        sec("Phone Link", &[
            Lede("As notificações do celular que chegam ao Windows pelo Phone Link. O Orion lê só quando você pede, nada sai do computador. Responder SMS continua no Phone Link."),
            row("Ler notificações do celular", "", Switch("casa.phonelink", false)),
            Status("casa.phonelink.estado", "Desligado."),
        ]),
    ],
};

const LOGS: Item = row("Logs de depuração", "Arquivos de log detalhados para suporte", Btns(&[("logs.open", "Abrir pasta", Normal)]));

const SISTEMA: Page = Page {
    id: "sistema",
    label: "Sistema",
    keywords: "ram memória saúde vram placa vídeo gpu cuda descarregar inicialização atalho bandeja atualizações backup drive pastas versão atalhos teclado comandos terminais maestro agentes sobre obelyx licença dependências bibliotecas segurança falhas rustsec cargo",
    sections: &[
        sec("Saúde do computador", &[
            Lede("O que está carregado agora, onde roda e quanto ocupa. A voz e a visão aparecem aqui quando estão na placa de vídeo."),
            Status("saude.itens", "Sem leitura neste momento."),
            Num("sys.ram", "de RAM em uso agora pelo Orion"),
            Bars("sys.ram.partes", "Sem leitura de memória neste momento."),
            Bars("saude.vram", "Sem leitura da placa de vídeo."),
            row("Descarregar o modelo local", "Tira o modelo da placa e da RAM agora; a próxima resposta local carrega de novo", Btns(&[("saude.descarregar", "Descarregar", Normal), ("saude.atualizar", "Atualizar", Normal)])),
        ]),
        sec("Janela", &[
            Status("sys.atalhos", "Atalhos globais indisponíveis neste sistema."),
            row("Iniciar com o Windows", "Abre minimizado na bandeja; fechar a janela também vai para a bandeja", Switch("sys.boot", false)),
        ]),
        sec("Maestro", &[
            Lede("O terminal que planeja as missões: divide o pedido, escolhe quem faz cada parte e monta o canvas."),
            row("Quem é o Maestro", "", Seg("maestro", &["Claude", "Codex", "Orion"], 0)),
        ]),
        sec("Atualizações e backup", &[
            Status("sys.atualizacao", "Sem informação de atualização."),
            Status("sys.backup", "Backup automático desligado."),
            row("Exportar", "Banco e configurações num arquivo criptografado, para trocar de PC", Btns(&[("export", "Exportar", Normal)])),
        ]),
        sec("Dependências", &[
            Lede("O Orion confere as bibliotecas que usa contra a base pública de falhas do Rust (RustSec), guardada neste computador. Verificar não usa a internet; só atualizar a base baixa os avisos do GitHub."),
            Status("deps.resumo", "Ainda não verificado."),
            Status("deps.achados", "Nenhuma falha nem aviso aberto."),
            row("Verificar agora", "Lê o Cargo.lock do código do Orion e a base local", Btns(&[("deps.verificar", "Verificar", Normal)])),
            row("Atualizar a base", "Baixa só os avisos da RustSec, cerca de 3 MB", Btns(&[("deps.base", "Atualizar", Normal)])),
            row("Atualizar a base toda semana", "Baixa de novo quando passar de 7 dias", Switch("deps.auto", false)),
        ]),
        sec("Avançado", &[
            row("Mostrar avançado", "Opções de suporte", Switch("sys.advanced", false)),
            Adv(&LOGS),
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
    Group { label: "Este computador", pages: &[VOZ, AO_VIVO, CASA, SISTEMA] },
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
    let mut found: Vec<&'static Page> = pages()
        .filter(|p| {
            if q.is_empty() {
                return true;
            }
            let mut hay = format!("{} {}", p.label, p.keywords);
            for s in p.sections {
                hay.push(' ');
                hay.push_str(s.title);
                for i in s.items {
                    if let Row { title, desc, .. } | Adv(Row { title, desc, .. }) = i {
                        hay.push_str(&format!(" {title} {desc}"));
                    }
                }
            }
            fold(&hay).contains(&q)
        })
        .collect();
    // a página cujo nome bate vem antes das que só citam a palavra ("memória" abre Memória, não Modelos)
    found.sort_by_key(|p| !fold(p.label).contains(&q));
    found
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

/// Um interruptor que o núcleo informou (lista em `Item::Toggles`).
#[derive(Clone, Debug, PartialEq)]
pub struct ToggleData {
    pub id: String,
    pub title: String,
    pub desc: String,
    pub on: bool,
}

/// Um item para a pessoa escolher (resposta `pick` de uma ação).
#[derive(Clone, Debug, PartialEq)]
pub struct PickItem {
    pub id: String,
    pub title: String,
    pub desc: String,
}

/// Escolha pedida pelo principal depois de uma ação: título, itens e a ação que recebe `{"id"}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub title: String,
    pub then: String,
    pub items: Vec<PickItem>,
}

/// Uma permissão pedida, com a caixa que concede (marcada pela pessoa).
#[derive(Clone, Debug, PartialEq)]
pub struct Permission {
    pub key: String,
    pub title: String,
    pub desc: String,
    pub on: bool,
}

/// Um campo do diálogo de permissões. `needs`: só aparece com essa permissão marcada, e aí é obrigatório.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewField {
    pub key: String,
    pub label: String,
    pub placeholder: String,
    pub secret: bool,
    pub needs: String,
}

/// Diálogo de permissões de um plugin (F19.03): o que ele pede, caixa por caixa. A ação `then` recebe
/// `{"id","digest","permissions":[chaves marcadas],"fields":{…}}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    pub title: String,
    pub note: String,
    pub then: String,
    pub id: String,
    pub digest: String,
    pub ok: String,
    pub permissions: Vec<Permission>,
    pub fields: Vec<ReviewField>,
}

impl Review {
    fn parse(v: &Value) -> Option<Self> {
        let list = |k: &str| v[k].as_array().map(|a| a.iter().take(MAX_REVIEW).filter(|x| !txt(x, "key").is_empty()).cloned().collect::<Vec<_>>()).unwrap_or_default();
        let r = Self {
            title: txt(v, "title"),
            note: txt(v, "note"),
            then: txt(v, "then"),
            id: txt(v, "id"),
            digest: txt(v, "digest"),
            ok: Some(txt(v, "ok")).filter(|t| !t.is_empty()).unwrap_or_else(|| "Conceder".into()),
            permissions: list("permissions").iter().map(|p| Permission { key: txt(p, "key"), title: txt(p, "title"), desc: txt(p, "desc"), on: p["on"].as_bool().unwrap_or(false) }).collect(),
            fields: list("fields").iter().map(|f| ReviewField { key: txt(f, "key"), label: txt(f, "label"), placeholder: txt(f, "placeholder"), secret: f["secret"].as_bool().unwrap_or(false), needs: txt(f, "needs") }).collect(),
        };
        (!r.then.is_empty() && !r.id.is_empty()).then_some(r)
    }

    fn granted(&self, key: &str) -> bool {
        self.permissions.iter().any(|p| p.key == key && p.on)
    }

    /// O campo aparece: sem `needs`, sempre; com ele, só se a permissão está marcada.
    pub fn shows(&self, f: &ReviewField) -> bool {
        f.needs.is_empty() || self.granted(&f.needs)
    }

    /// Pode conceder: algo marcado e os campos à vista preenchidos.
    pub fn ready(&self, form: &HashMap<String, String>) -> bool {
        self.permissions.iter().any(|p| p.on) && self.fields.iter().filter(|f| self.shows(f)).all(|f| form.get(&f.key).is_some_and(|v| !v.trim().is_empty()))
    }

    /// Corpo da ação: só o que está marcado e à vista.
    pub fn arg(&self, form: &HashMap<String, String>) -> Value {
        let permissions: Vec<&str> = self.permissions.iter().filter(|p| p.on).map(|p| p.key.as_str()).collect();
        let fields: serde_json::Map<String, Value> = self.fields.iter().filter(|f| self.shows(f)).filter_map(|f| form.get(&f.key).map(|v| (f.key.clone(), json!(v.trim())))).collect();
        json!({"id": self.id, "digest": self.digest, "permissions": permissions, "fields": fields})
    }
}

/// O que a tela faz com a resposta de uma ação: aviso, valores novos e, às vezes, uma escolha ou uma revisão.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub toast: Option<String>,
    pub values: Vec<(String, Value)>,
    pub pick: Option<Pick>,
    pub review: Option<Review>,
}

impl Reply {
    /// Texto vira aviso; objeto traz `toast`, `values` e `pick` (`{"title","then","items":[{"id","title","desc"}]}`).
    pub fn parse(v: &Value) -> Self {
        if let Some(t) = v.as_str() {
            return Self { toast: Some(t.to_string()), ..Default::default() };
        }
        let toast = v.get("toast").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string);
        let values = v.get("values").and_then(Value::as_object).map(|o| o.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default();
        let pick = v.get("pick").filter(|p| p.is_object()).map(|p| Pick {
            title: txt(p, "title"),
            then: txt(p, "then"),
            items: p["items"].as_array().map(|a| a.iter().take(MAX_LIST).filter(|i| !txt(i, "id").is_empty()).map(|i| PickItem { id: txt(i, "id"), title: txt(i, "title"), desc: txt(i, "desc") }).collect()).unwrap_or_default(),
        }).filter(|p| !p.then.is_empty());
        let review = v.get("review").and_then(Review::parse);
        Self { toast, values, pick, review }
    }
}

/// Teto de permissões e de campos de uma revisão: passa do que um manifesto pode pedir, para nada ficar escondido.
const MAX_REVIEW: usize = 256;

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
    /// Interruptores de `key`: `{"id","title","desc","on"}`; sem id fica de fora.
    pub fn toggles(&self, key: &str) -> Vec<ToggleData> {
        self.list(key)
            .iter()
            .filter(|t| !txt(t, "id").is_empty())
            .map(|t| ToggleData { id: txt(t, "id"), title: Some(txt(t, "title")).filter(|x| !x.is_empty()).unwrap_or_else(|| txt(t, "id")), desc: txt(t, "desc"), on: t["on"].as_bool().unwrap_or(false) })
            .collect()
    }
    /// Marca um interruptor de `key` (a tela muda na hora; o núcleo confirma na próxima leitura).
    pub fn set_toggle(&mut self, key: &str, id: &str, on: bool) {
        if let Some(Value::Array(a)) = self.0.get_mut(key) {
            for t in a.iter_mut().filter(|t| t["id"] == id) {
                t["on"] = json!(on);
            }
        }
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
                let i = match i {
                    Adv(inner) => *inner,
                    i => i,
                };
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
    fn ten_pages_in_three_groups() {
        assert_eq!(pages().count(), 10);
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
        assert_eq!(ids("").len(), 10);
        assert!(ids("alexa").contains(&"casa"));
        assert!(ids("MEMORIA").contains(&"memoria"));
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
        assert!(page("uso").unwrap().sections.iter().all(|s| s.items.iter().all(|i| matches!(i, Lede(..) | Bars(..)))));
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
    fn nenhum_valor_inventado_nas_telas() {
        // números, gastos e estados vêm do núcleo: nenhum selo fixo além da versão e da licença
        for p in pages() {
            for s in p.sections {
                for i in s.items {
                    if let Row { ctl: Badge(t, _), title, .. } = i {
                        assert!(["Orion", "Licença"].contains(title), "{title}: selo fixo {t}");
                    }
                }
            }
        }
        for k in ["mcp.lista", "cat.lista", "voz.estado", "cam.luz", "sys.atalhos", "sys.atualizacao", "sys.backup"] {
            assert!(pages().flat_map(|p| p.sections.iter().flat_map(|s| s.items.iter())).any(|i| matches!(i, Status(x, _) if *x == k)), "{k} sem lugar");
        }
    }

    #[test]
    fn catalogo_de_conectores_pede_o_segredo_escondido() {
        assert_eq!(ask("cat.github").unwrap().fields.iter().map(|f| (f.key, f.secret)).collect::<Vec<_>>(), [("token", true)]);
        assert_eq!(ask("cat.linear").unwrap().fields.iter().map(|f| (f.key, f.secret)).collect::<Vec<_>>(), [("token", true)]);
        assert_eq!(ask("cat.postgres").unwrap().fields.iter().map(|f| (f.key, f.secret)).collect::<Vec<_>>(), [("programa", false), ("endereco", true)]);
        assert_eq!(ask("cat.slack").unwrap().fields.iter().map(|f| (f.key, f.secret)).collect::<Vec<_>>(), [("client_id", false), ("client_secret", true)]);
        assert!(ask("cat.notion").unwrap().fields.is_empty(), "a Notion só abre o login");
        assert_eq!(pages().find(|p| p.id == "conectores").unwrap().label, "Conectores e extensões");
    }

    #[test]
    fn casa_esconde_codigo_e_token() {
        assert_eq!(ask("casa.add_pc").unwrap().fields.iter().map(|f| (f.key, f.secret)).collect::<Vec<_>>(), [("nome", false), ("codigo", true)]);
        assert_eq!(ask("casa.ha.conectar").unwrap().fields.iter().map(|f| (f.key, f.secret)).collect::<Vec<_>>(), [("url", false), ("token", true)]);
        // tudo começa desligado
        for k in ["casa.ponte", "casa.alexa", "casa.alexa.perguntas", "casa.phonelink"] {
            assert!(page("casa").unwrap().sections.iter().flat_map(|s| s.items.iter()).any(|i| matches!(i, Row { ctl: Switch(x, false), .. } if *x == k)), "{k}");
        }
    }

    #[test]
    fn acoes_que_pedem_texto() {
        for k in ["key.gemini", "key.groq", "key.cohere"] {
            let a = ask(k).unwrap();
            assert_eq!(a.fields.iter().map(|f| f.key).collect::<Vec<_>>(), ["value", "senha"]);
            assert!(a.fields.iter().all(|f| f.secret), "{k}: chave ou senha aparece na tela");
        }
        let mcp = ask("mcp.add").unwrap();
        assert_eq!(mcp.fields.iter().map(|f| f.key).collect::<Vec<_>>(), ["id", "target"]);
        assert!(ask("logout").is_none());
        // toda ação com diálogo existe em algum botão
        let botoes: Vec<&str> = pages()
            .flat_map(|p| p.sections.iter().flat_map(|s| s.items.iter()))
            .filter_map(|i| if let Row { ctl: Btns(b), .. } = i { Some(b.iter().map(|x| x.0)) } else { None })
            .flatten()
            .collect();
        for k in ["key.gemini", "key.groq", "key.cohere", "mcp.add"] {
            assert!(botoes.contains(&k), "{k} sem botão");
        }
    }

    #[test]
    fn interruptores_e_respostas_do_nucleo() {
        let mut v = Values::from_init(&json!({"values":{"skills.lista":[{"id":"a","title":"Auditoria","on":true},{"id":"","on":true},{"id":"b"}]}}));
        let t = v.toggles("skills.lista");
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].title, "b");
        assert!(t[0].on && !t[1].on);
        v.set_toggle("skills.lista", "b", true);
        assert!(v.toggles("skills.lista")[1].on);

        let r = Reply::parse(&json!("Pronto"));
        assert_eq!(r.toast.as_deref(), Some("Pronto"));
        let rev = Reply::parse(&json!({"review":{"title":"Eco","then":"plug.grant","id":"eco","digest":"ab","permissions":[{"key":"wasm:eco","title":"Rodar"},{"key":"wasm-read:eco","title":"Ler"},{"title":"sem chave"}],"fields":[{"key":"pasta:eco","label":"Pasta","needs":"wasm-read:eco"}]}})).review;
        let mut rev = rev.expect("revisão");
        let mut form = HashMap::new();
        assert_eq!(rev.permissions.len(), 2);
        assert!(!rev.ready(&form), "nada marcado não concede");
        rev.permissions[0].on = true;
        assert!(rev.ready(&form), "campo escondido não é exigido");
        rev.permissions[1].on = true;
        assert!(!rev.ready(&form), "pasta obrigatória quando a leitura está marcada");
        form.insert("pasta:eco".to_string(), " C:\\Notas ".to_string());
        assert_eq!(rev.arg(&form), json!({"id":"eco","digest":"ab","permissions":["wasm:eco","wasm-read:eco"],"fields":{"pasta:eco":"C:\\Notas"}}));
        rev.permissions[1].on = false;
        assert_eq!(rev.arg(&form)["fields"], json!({}), "campo de permissão desmarcada não vai");
        assert!(Reply::parse(&json!({"review":{"title":"x"}})).review.is_none());
        let r = Reply::parse(&json!({"toast":"Guardada","values":{"mcp.lista":[]},"pick":{"title":"Modelos","then":"local.get","items":[{"id":"q","title":"Qwen"},{"title":"sem id"}]}}));
        assert_eq!(r.values.len(), 1);
        let p = r.pick.unwrap();
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.then, "local.get");
        assert!(Reply::parse(&json!({"pick":{"items":[]}})).pick.is_none(), "escolha sem ação seguinte não abre");
    }

    #[test]
    fn avancado_entra_na_busca_e_nas_chaves() {
        assert!(search("logs").iter().any(|p| p.id == "sistema"));
        assert!(keys().contains(&"sys.advanced"));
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
