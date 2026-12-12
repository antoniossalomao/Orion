//! `orion-settings`: abre as Configurações sozinhas, com dados de exemplo, para ver e capturar as telas.
//! Uso: `orion-settings [--page=geral|conta|privacidade|modelos|uso|memoria|conectores|voz|sistema]`.
//! Com a variável `ORION_CONFIGURACOES_UI` definida, é o filho do `orion.exe` e fala com ele por stdin/stdout.
#![cfg_attr(windows, windows_subsystem = "windows")]

use orion_settings::link::Link;
use orion_settings::ui::{run, Launch};
use serde_json::json;

fn main() {
    let page = std::env::args().find_map(|a| a.strip_prefix("--page=").map(str::to_string));
    if std::env::var_os(orion_settings::CHILD_ENV).is_some() {
        match Link::connect() {
            Ok((link, init)) => run(Launch { init, link, page }),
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
        "modelos.locais":[{"title":"Qwen 2.5 7B","desc":"Em uso quando não há internet ou cota","badge":"ativo","tone":"ok"}]
    }});
    run(Launch { init, link: Link::preview(), page });
}
