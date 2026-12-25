//! `orion-settings`: abre as Configurações sozinhas, com dados de exemplo, para ver e capturar as telas.
//! Uso: `orion-settings [--en] [--page=geral|conta|privacidade|modelos|uso|memoria|conectores|voz|sistema]`.
//! Com a variável `ORION_CONFIGURACOES_UI` definida, é o filho do `orion.exe` e fala com ele por stdin/stdout.
#![cfg_attr(windows, windows_subsystem = "windows")]

use orion_settings::link::Link;
use orion_settings::ui::{run, Launch};
use serde_json::json;

fn main() {
    let page = std::env::args().find_map(|a| a.strip_prefix("--page=").map(str::to_string));
    let en = std::env::args().any(|a| a == "--en");
    if std::env::var_os(orion_settings::CHILD_ENV).is_some() {
        match Link::connect() {
            Ok((link, init)) => run(Launch { init, link, page, en }),
            Err(e) => eprintln!("orion-settings: {e}"),
        }
        return;
    }
    // dados de exemplo só para ver e capturar as telas; o `orion.exe` manda os reais no `init`
    let init = json!({"values":{
        "name":"Antônio","call":"Antônio","tools.0":true,"auto":false,
        "uso.apis":[
            {"label":"Gateway de modelos","pct":62,"detail":"930 de 1.500 hoje"},
            {"label":"Groq (transcrição)","pct":100,"detail":"esgotada até 00:00"},
            {"label":"Brave Search","pct":9,"detail":"180 de 2.000 no mês"}
        ],
        "uso.assinaturas":[{"label":"Claude","pct":41,"detail":"82 de 200 na semana"},{"label":"Codex","pct":23,"detail":"46 de 200 na semana"}],
        "modelos.ordem":[
            {"title":"1 · Google AI Studio (Gemini)","desc":"930 de 1.500 chamadas hoje","badge":"ativo","tone":"ok"},
            {"title":"2 · Groq","desc":"Sem cota até 00:00","badge":"esgotada","tone":"warn"},
            {"title":"3 · Cohere","desc":"Chave no cofre do sistema, sem teto diário","badge":"configurado","tone":"plain"}
        ],
        "modelos.locais":[{"title":"Qwen 2.5 7B","desc":"Em uso quando não há internet ou cota","badge":"ativo","tone":"ok"}],
        "mcp.lista":[{"title":"github","desc":"Comando local","badge":"conectado","tone":"ok"}],
        "cat.lista":[
            {"title":"GitHub","desc":"Repositórios, issues e pull requests pelo servidor oficial do GitHub.","badge":"conectado","tone":"ok"},
            {"title":"Slack","desc":"Canais, conversas e busca de mensagens pelo servidor oficial do Slack. O Slack só aceita login OAuth com um app Slack registrado por você, e a janela ainda não faz login OAuth de servidor MCP.","badge":"precisa de OAuth","tone":"plain"},
            {"title":"PostgreSQL","desc":"Esquemas, consultas e saúde do banco pelo Postgres MCP Pro, em modo restrito (só leitura).","badge":"disponível","tone":"plain"},
            {"title":"Notion","desc":"Páginas e bancos de dados pelo servidor oficial da Notion. A Notion só aceita login OAuth no servidor oficial, e a janela ainda não faz login OAuth de servidor MCP.","badge":"precisa de OAuth","tone":"plain"},
            {"title":"Linear","desc":"Issues, projetos e times pelo servidor oficial do Linear.","badge":"disponível","tone":"plain"}
        ],
        "plug.lista":[{"id":"contador","title":"Contador de palavras 1.0.0","desc":"Desligado; ligue para revisar as permissões. Conta palavras das suas notas.","on":false}],
        "ctx.lista":[{"id":"claude-code","title":"Claude Code","desc":"Só leitura: busca, fatos. Vale até 24/01/2027","on":true},{"id":"cursor","title":"Cursor","desc":"Desconectado","on":false},{"id":"zed","title":"Zed","desc":"Desconectado","on":false}],
        "skills.lista":[{"id":"auditoria","title":"auditoria-seguranca","desc":"Revisão de segurança de mudanças","on":true}],
        "voz.estado":[{"title":"Voz do Orion","desc":"Charon, pelo Gemini. Usa a mesma chave do Gemini.","badge":"Charon","tone":"plain"},
            {"title":"Crédito de voz do mês","desc":"Ao chegar no teto, a voz fica indisponível até o dia 1º","badge":"US$ 0,40 de 10,00","tone":"plain"}],
        "cam.allowed":true,
        "cam.luz":[{"title":"Câmera agora","desc":"Ligada agora, com vídeo ao vivo","badge":"ligada","tone":"plain"}],
        "sys.ram":"296 MB",
        "sys.ram.partes":[{"label":"Núcleo","pct":72,"detail":"214 MB"},{"label":"Janelas (interface e ilha)","pct":28,"detail":"82 MB"}],
        "sys.atalhos":[{"title":"Atalhos globais","desc":"Ctrl + Alt + Espaço abre a mini barra · Ctrl + Alt + O captura rápida · Ctrl + Alt + P pânico","badge":"ativos","tone":"ok"}],
        "sys.atualizacao":[{"title":"Atualizações","desc":"Baixa do GitHub Releases em segundo plano e instala ao fechar","badge":"versão 0.1.0","tone":"plain"}],
        "sys.backup":[{"title":"Backup automático","desc":"Banco e configurações, criptografados","badge":"11/12, 03:00","tone":"ok"}]
    }});
    run(Launch { init, link: Link::preview(), page, en });
}
