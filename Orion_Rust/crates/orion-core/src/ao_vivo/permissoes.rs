//! Permissão da sessão ao vivo (F28.05): vale enquanto a sessão está aberta, até o prazo e só nos programas da
//! lista. Dentro dela, o que é comum roda direto; o que pode ter consequência pede o cartão sempre, mesmo com a
//! autorização persistente ligada (REGRAS.md: confirmação fora de banda (canal autenticado)).
//!
//! O Orion não sabe com certeza o que um botão faz. Por isso a regra olha o nome do item e o tipo de programa:
//! - enviar, apagar, comprar e publicar (e os sinônimos) pedem o cartão em qualquer programa;
//! - em e-mail, banco, loja e mensageiro, botão de nome desconhecido também pede.

use crate::tools::apps::model::sem_acento;
use std::time::{Duration, Instant};

/// Ferramentas registradas na política, todas com cartão a cada uso.
pub const TOOL_SENSIVEL: &str = "ao_vivo_acao_sensivel";
pub const TOOL_LIBERAR: &str = "ao_vivo_liberar_programa";
pub const TOOL_CAPTURA: &str = "ao_vivo_captura_avulsa";
pub const TOOLS: [&str; 3] = [TOOL_SENSIVEL, TOOL_LIBERAR, TOOL_CAPTURA];

/// Classes de risco do modo ao vivo, registradas na montagem: cartão sempre, autorização persistente não vale.
pub fn specs() -> Vec<orion_policy::ToolSpec> {
    TOOLS
        .iter()
        .map(|n| {
            let mut s = orion_policy::ToolSpec::new(*n, orion_policy::Risk::Exec).confirm();
            s.always_confirm = true;
            s
        })
        .collect()
}

/// Lista padrão de programas (nomes do executável, sem `.exe`).
pub const PROGRAMAS_PADRAO: &str = "notepad, explorer, excel, winword, powerpnt, chrome, msedge, firefox, code, calc";

/// Lê a lista das Configurações: separada por vírgula, ponto e vírgula ou linha; minúsculas e sem `.exe`.
pub fn lista_de_programas(texto: &str) -> Vec<String> {
    let mut v: Vec<String> = texto
        .split([',', ';', '\n'])
        .map(|p| crate::screen_memory::nome_de_app(p.trim()))
        .filter(|p| !p.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Tipo de programa para a regra do botão desconhecido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Categoria {
    Email,
    Banco,
    Loja,
    Mensageiro,
    Comum,
}

const EMAIL_PROG: &[&str] = &["outlook", "olk", "hxoutlook", "thunderbird", "mailspring", "em client", "mail"];
const MENSAGEIRO_PROG: &[&str] = &["whatsapp", "telegram", "discord", "slack", "ms-teams", "teams", "signal", "messenger", "skype", "zoom"];
const EMAIL_TITULO: &[&str] = &["gmail", "outlook", "caixa de entrada", "inbox", "yahoo mail", "proton mail", "e-mail", "webmail"];
const BANCO_TITULO: &[&str] = &[
    "banco", "bank", "itau", "bradesco", "nubank", "santander", "caixa economica", "banco do brasil", "inter ", "c6", "sicredi", "sicoob", "btg", "xp investimentos", "mercado pago", "picpay", "paypal",
    "internet banking", "pix", "fatura", "boleto",
];
const LOJA_TITULO: &[&str] = &["amazon", "mercado livre", "shopee", "magalu", "magazine luiza", "aliexpress", "americanas", "casas bahia", "shein", "carrinho", "checkout", "finalizar compra", "loja", "ifood", "steam"];
const MENSAGEIRO_TITULO: &[&str] = &["whatsapp", "telegram", "discord", "slack", "teams", "messenger", "instagram", "direct", "linkedin"];

pub fn categoria(programa: &str, titulo: &str) -> Categoria {
    let (p, t) = (sem_acento(programa), sem_acento(titulo));
    if EMAIL_PROG.iter().any(|x| p == *x) || EMAIL_TITULO.iter().any(|x| t.contains(x)) {
        return Categoria::Email;
    }
    if MENSAGEIRO_PROG.iter().any(|x| p.starts_with(x)) || MENSAGEIRO_TITULO.iter().any(|x| t.contains(x)) {
        return Categoria::Mensageiro;
    }
    if BANCO_TITULO.iter().any(|x| t.contains(x)) {
        return Categoria::Banco;
    }
    if LOJA_TITULO.iter().any(|x| t.contains(x)) {
        return Categoria::Loja;
    }
    Categoria::Comum
}

/// Palavras do nome do item que pedem cartão em qualquer programa: enviar, apagar, comprar, publicar.
const CONSEQUENTES: &[(&str, &str)] = &[
    ("enviar", "enviar"), ("envia", "enviar"), ("send", "enviar"), ("responder", "enviar"), ("reply", "enviar"), ("encaminhar", "enviar"), ("forward", "enviar"), ("transferir", "enviar"),
    ("pix", "enviar"), ("transfer", "enviar"),
    ("apagar", "apagar"), ("excluir", "apagar"), ("deletar", "apagar"), ("delete", "apagar"), ("remover", "apagar"), ("remove", "apagar"), ("lixeira", "apagar"), ("trash", "apagar"),
    ("esvaziar", "apagar"), ("descartar", "apagar"), ("discard", "apagar"), ("nao salvar", "apagar"), ("don't save", "apagar"), ("formatar", "apagar"), ("desinstalar", "apagar"), ("uninstall", "apagar"),
    ("substituir", "apagar"), ("replace", "apagar"),
    ("comprar", "comprar"), ("buy", "comprar"), ("pagar", "comprar"), ("pay", "comprar"), ("finalizar pedido", "comprar"), ("fazer pedido", "comprar"), ("place order", "comprar"),
    ("checkout", "comprar"), ("assinar", "comprar"), ("subscribe", "comprar"), ("contratar", "comprar"), ("confirmar compra", "comprar"), ("adicionar ao carrinho", "comprar"),
    ("publicar", "publicar"), ("publish", "publicar"), ("postar", "publicar"), ("post", "publicar"), ("tweet", "publicar"), ("compartilhar", "publicar"), ("share", "publicar"),
    ("enviar para revisao", "publicar"), ("merge", "publicar"), ("deploy", "publicar"),
];

/// Nomes que, mesmo em e-mail, banco, loja e mensageiro, só navegam.
const SO_NAVEGAM: &[&str] = &[
    "voltar", "back", "avancar", "forward page", "fechar", "close", "minimizar", "minimize", "maximizar", "maximize", "restaurar", "restore", "buscar", "pesquisar", "search", "procurar",
    "menu", "mais opcoes", "more options", "proximo", "next", "anterior", "previous", "expandir", "expand", "recolher", "collapse", "ajuda", "help", "filtrar", "filter", "ordenar", "sort",
    "inicio", "home", "caixa de entrada", "inbox", "rolar", "atualizar", "refresh", "zoom", "configuracoes",
];

/// O que fazer com a ação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decisao {
    Livre,
    /// Pede o cartão; o texto explica o porquê.
    Cartao(String),
}

/// Palavra do item que pede cartão, se houver ("enviar", "apagar", "comprar" ou "publicar").
pub fn consequencia(nome: &str) -> Option<&'static str> {
    let n = format!(" {} ", sem_acento(nome).replace(|c: char| !c.is_alphanumeric() && c != '\'', " "));
    CONSEQUENTES.iter().find(|(p, _)| n.contains(&format!(" {p} ")) || (p.contains(' ') && n.contains(p))).map(|(_, k)| *k)
}

fn so_navega(nome: &str) -> bool {
    let n = sem_acento(nome);
    let n = n.trim();
    SO_NAVEGAM.iter().any(|s| n == *s || n.starts_with(&format!("{s} ")))
}

/// Decide se `acao` no item `nome` (tipo `tipo`) do `programa`/`titulo` roda direto ou pede cartão.
/// Digitar e selecionar não disparam nada sozinhos; quem envia é o botão.
pub fn classificar(acao: &str, nome: &str, tipo: &str, programa: &str, titulo: &str) -> Decisao {
    let ativa = matches!(acao, "clicar" | "abrir" | "clicar_posicao");
    if !ativa {
        return Decisao::Livre;
    }
    if let Some(k) = consequencia(nome) {
        return Decisao::Cartao(format!("ação para {k}: «{}»", nome.trim()));
    }
    let cat = categoria(programa, titulo);
    if cat != Categoria::Comum && matches!(tipo, "botao" | "link" | "item" | "menu" | "posicao") && !so_navega(nome) {
        let onde = match cat {
            Categoria::Email => "e-mail",
            Categoria::Banco => "banco",
            Categoria::Loja => "loja",
            Categoria::Mensageiro => "mensageiro",
            Categoria::Comum => "",
        };
        let nome = if nome.trim().is_empty() { "sem nome" } else { nome.trim() };
        return Decisao::Cartao(format!("botão «{nome}» num programa de {onde}: não sei o que ele faz"));
    }
    Decisao::Livre
}

/// A permissão que a sessão recebeu ao abrir.
#[derive(Debug, Clone)]
pub struct Permissao {
    pub inicio: Instant,
    pub duracao: Duration,
    /// Programas da lista; mais os liberados por cartão nesta sessão.
    pub programas: Vec<String>,
}

impl Permissao {
    pub fn nova(duracao: Duration, programas: Vec<String>) -> Self {
        Self { inicio: Instant::now(), duracao, programas }
    }

    pub fn restante(&self) -> Duration {
        self.duracao.saturating_sub(self.inicio.elapsed())
    }

    pub fn venceu(&self) -> bool {
        self.inicio.elapsed() >= self.duracao
    }

    /// O programa está na lista? Lista vazia não libera nada.
    pub fn programa_liberado(&self, programa: &str) -> bool {
        let p = crate::screen_memory::nome_de_app(programa);
        !p.is_empty() && self.programas.contains(&p)
    }

    pub fn liberar(&mut self, programa: &str) {
        let p = crate::screen_memory::nome_de_app(programa);
        if !p.is_empty() && !self.programas.contains(&p) {
            self.programas.push(p);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn enviar_apagar_comprar_publicar_pedem_cartao_em_qualquer_lugar() {
        for nome in ["Enviar", "Excluir arquivo", "Comprar agora", "Publicar", "Mover para a lixeira", "Não salvar", "Finalizar pedido"] {
            assert!(matches!(classificar("clicar", nome, "botao", "notepad", "Sem título"), Decisao::Cartao(_)), "{nome}");
        }
        assert_eq!(classificar("clicar", "Salvar", "botao", "notepad", "Sem título"), Decisao::Livre);
        assert_eq!(classificar("digitar", "Enviar", "campo", "outlook", "Caixa de entrada"), Decisao::Livre, "digitar não envia");
        assert_eq!(consequencia("Postagem"), None, "palavra inteira, não pedaço");
    }

    #[test]
    fn botao_desconhecido_em_email_banco_loja_e_mensageiro() {
        assert!(matches!(classificar("clicar", "Arquivar", "botao", "outlook", "Caixa de entrada - Outlook"), Decisao::Cartao(_)));
        assert!(matches!(classificar("clicar", "", "botao", "chrome", "Itaú - Internet Banking"), Decisao::Cartao(_)));
        assert!(matches!(classificar("clicar", "Continuar", "botao", "msedge", "Carrinho - Amazon.com.br"), Decisao::Cartao(_)));
        assert!(matches!(classificar("clicar", "Joana", "item", "whatsapp", "WhatsApp"), Decisao::Cartao(_)));
        assert_eq!(classificar("clicar", "Voltar", "botao", "outlook", "Caixa de entrada - Outlook"), Decisao::Livre);
        assert_eq!(classificar("clicar", "Pesquisar", "botao", "chrome", "Amazon.com.br"), Decisao::Livre);
        assert_eq!(classificar("clicar", "Negrito", "botao", "winword", "Documento1 - Word"), Decisao::Livre);
    }

    #[test]
    fn lista_e_prazo() {
        let l = lista_de_programas("Notepad.exe; excel\n chrome, , excel");
        assert_eq!(l, vec!["chrome", "excel", "notepad"]);
        let mut p = Permissao::nova(Duration::from_secs(60), l);
        assert!(p.programa_liberado("EXCEL") && !p.programa_liberado("outlook"));
        p.liberar("outlook.exe");
        assert!(p.programa_liberado("outlook"));
        assert!(!p.venceu() && p.restante() <= Duration::from_secs(60));
        assert!(!Permissao::nova(Duration::ZERO, vec![]).programa_liberado("notepad"));
        assert!(Permissao::nova(Duration::ZERO, vec![]).venceu());
    }
}
