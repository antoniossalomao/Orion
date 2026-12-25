//! Protocolo entre a janela (filho) e o processo principal: uma linha JSON por mensagem.
//!
//! Principal → filho: `{"init":{valores}}` na primeira linha e depois `{"id":N,"ok":…}` ou `{"id":N,"err":"…"}`.
//! Filho → principal: `{"id":0,"op":"set","arg":{"key":…,"value":…}}` (sem resposta) e
//! `{"id":N,"op":"action","arg":{"name":…,"arg":…}}` (com resposta: o texto do aviso, ou um objeto com
//! `toast`, `values` a atualizar na tela e `pick` para a pessoa escolher um item da lista).
use serde_json::{json, Value};
use std::sync::Arc;

/// Ponte para quem hospeda as Configurações: avisar valor e pedir ação (bloqueia, rodar fora da thread de interface).
#[derive(Clone)]
pub struct Bridge {
    pub set: Arc<dyn Fn(&str, Value) + Send + Sync>,
    pub action: Arc<dyn Fn(&str, Value) -> Result<Value, String> + Send + Sync>,
}

/// Cliente da janela. Em `preview` (sem processo principal) aceita tudo e responde com um aviso de exemplo.
#[derive(Clone)]
pub struct Link {
    preview: bool,
    /// Quando a janela principal hospeda as Configurações, os pedidos passam por ela em vez do stdin/stdout.
    bridge: Option<Bridge>,
    ch: orion_ui::ipc::Channel,
}

impl PartialEq for Link {
    fn eq(&self, other: &Self) -> bool {
        self.preview == other.preview && self.bridge.is_some() == other.bridge.is_some() && self.ch == other.ch
    }
}

impl Link {
    /// Lê a linha `init` do principal e passa a atender as respostas numa thread própria.
    pub fn connect() -> Result<(Self, Value), String> {
        let (ch, values) = orion_ui::ipc::Channel::connect(|_| {})?;
        Ok((Self { preview: false, bridge: None, ch }, values))
    }

    pub fn preview() -> Self {
        Self { preview: true, bridge: None, ch: Default::default() }
    }

    /// Link que repassa tudo a `bridge` (janela principal).
    pub fn hosted(bridge: Bridge) -> Self {
        Self { preview: false, bridge: Some(bridge), ch: Default::default() }
    }

    /// Avisa que um valor mudou. Não espera resposta.
    pub fn set(&self, key: &str, value: Value) {
        if let Some(b) = &self.bridge {
            (b.set)(key, value);
        } else if !self.preview {
            self.ch.notify("set", json!({"key":key,"value":value}));
        }
    }

    /// Pede uma ação ao principal, com o que a pessoa digitou ou escolheu em `arg` (ou `null`), e devolve a
    /// resposta: texto do aviso ou objeto (`toast`, `values`, `pick`). Bloqueia a thread que chama.
    pub fn action(&self, name: &str, arg: Value) -> Result<Value, String> {
        if let Some(b) = &self.bridge {
            return (b.action)(name, arg);
        }
        if self.preview && name == "plug.set" {
            return Ok(json!({"values":{"plug.lista":[{"id":"contador","title":"Contador de palavras 1.0.0","desc":"Desligado; ligue para revisar as permissões. Conta palavras das suas notas.","on":false}]},"review":{
                "title":"Permissões de Contador de palavras","note":"Versão 1.0.0, licença MIT. Marque só o que quer conceder. Vale até você desligar ou fechar o Orion, e só para este pacote exato.",
                "then":"plug.grant","id":"contador","digest":"exemplo","ok":"Conceder e ligar",
                "permissions":[
                    {"key":"wasm:conta","title":"Rodar o módulo conta","desc":"Conta as palavras de uma nota. Roda isolado, sem internet e sem disco. Classe leitura: roda direto no chat."},
                    {"key":"wasm-read:conta","title":"conta: ler arquivos","desc":"Só leitura, só na pasta que você indicar. Segredos e pastas bloqueadas ficam de fora. O que ele devolve vai ao modelo."}
                ],
                "fields":[{"key":"wasm-read:conta","needs":"wasm-read:conta","label":"Pasta que conta pode ler","placeholder":"C:\\Users\\você\\Documentos\\Notas"}]
            }}));
        }
        if self.preview {
            return Ok(json!("Pronto (exemplo)"));
        }
        self.ch.call_blocking("action", json!({"name":name,"arg":arg}))
    }
}
