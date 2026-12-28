//! Comandos por regra do modo ao vivo (F28.02): o pedido simples ("clica em Salvar") vira uma ação sem
//! passar por modelo nenhum. O que a regra não entende vai para o agente, se ele estiver ligado.
//!
//! A regra só reconhece a forma do pedido; quem confere se o item existe, se a janela pode e se a ação pede
//! cartão é a camada da tela e a permissão da sessão (REGRAS.md: conteúdo externo é dado, nunca instrução).

use crate::tools::apps::model::sem_acento;

/// O que a regra entendeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Comando {
    /// Para o que está na fila e segura as próximas ações até "continua".
    Pausar,
    Retomar,
    /// Esquece a tarefa em andamento (a sessão continua).
    Cancelar,
    /// Fecha a sessão.
    Encerrar,
    Clicar { alvo: String },
    /// Abre um item da janela (duplo clique) ou, se não houver item com esse nome, o programa.
    Abrir { alvo: String },
    /// Digita no campo nomeado ou, sem campo, no documento ou no único campo da janela em uso.
    Digitar { texto: String, campo: Option<String> },
    Selecionar { opcao: String, lista: Option<String> },
    TrocarJanela { nome: String },
    /// Aponta na tela sem clicar (modo "me ensina").
    Apontar { alvo: String },
    /// Diz o que a janela em uso mostra.
    Ler,
    /// Some com as marcas da tela.
    LimparMarcas,
    /// Combinação de teclas na janela em uso ("salva", "desfaz", "aperta Enter", "atalho Ctrl+Shift+S").
    Tecla { combo: Vec<u16>, nome: String },
    /// Minimizar, maximizar, restaurar ou fechar a janela em uso ou a nomeada.
    Janela { op: &'static str, nome: Option<String> },
    /// Círculo, destaque ou seta num item, sem clicar ("circula Salvar", "destaca o total").
    Desenhar { tipo: &'static str, alvo: String },
}

impl Comando {
    /// Comando que pode rodar com a frase ainda pela metade: não muda nada que não se desfaça sozinho
    /// (plano: o Whisper pode errar em trecho parcial).
    pub fn reversivel(&self) -> bool {
        matches!(self, Comando::Pausar | Comando::Retomar | Comando::Cancelar | Comando::Apontar { .. } | Comando::Ler | Comando::LimparMarcas | Comando::Desenhar { .. })
    }

    /// Nome curto para o registro (sem o texto digitado).
    pub fn nome(&self) -> &'static str {
        match self {
            Comando::Pausar => "pausar",
            Comando::Retomar => "retomar",
            Comando::Cancelar => "cancelar",
            Comando::Encerrar => "encerrar",
            Comando::Clicar { .. } => "clicar",
            Comando::Abrir { .. } => "abrir",
            Comando::Digitar { .. } => "digitar",
            Comando::Selecionar { .. } => "selecionar",
            Comando::TrocarJanela { .. } => "trocar_janela",
            Comando::Apontar { .. } => "apontar",
            Comando::Ler => "ler",
            Comando::LimparMarcas => "limpar_marcas",
            Comando::Tecla { .. } => "tecla",
            Comando::Janela { .. } => "janela",
            Comando::Desenhar { .. } => "desenhar",
        }
    }
}

/// Maior texto que um comando por regra aceita (o resto vai ao agente).
const MAX_FALA: usize = 300;

/// Tira pontuação das pontas, "Orion," do começo e "por favor" das pontas.
fn limpar(frase: &str) -> String {
    let mut t = frase.trim().trim_matches(|c: char| ".,;:!?¿¡\"'“”".contains(c)).trim().to_string();
    for vocativo in ["orion,", "orion ", "ei orion,", "ei orion "] {
        if sem_acento(&t).starts_with(vocativo) {
            t = t.chars().skip(vocativo.chars().count()).collect::<String>().trim().to_string();
        }
    }
    for cortesia in ["por favor,", "por favor", "pfv"] {
        let s = sem_acento(&t);
        if s.starts_with(cortesia) {
            t = t.chars().skip(cortesia.chars().count()).collect::<String>().trim().to_string();
        } else if s.ends_with(cortesia) {
            let n = t.chars().count() - cortesia.chars().count();
            t = t.chars().take(n).collect::<String>().trim().trim_end_matches(',').trim().to_string();
        }
    }
    t.trim_matches(|c: char| ".,;:!?\"'“”".contains(c)).trim().to_string()
}

/// Tira o artigo ou a palavra de apoio do começo do alvo ("no botão Salvar" → "Salvar").
fn alvo(resto: &str) -> String {
    let mut t = resto.trim().to_string();
    let apoios = [
        "no botao ", "no botão ", "na opcao ", "na opção ", "no menu ", "na aba ", "no link ", "no campo ", "na caixa ", "no item ", "o botao ", "o botão ", "a opcao ", "a opção ",
        "o menu ", "a aba ", "o link ", "o item ", "botao ", "botão ", "em ", "no ", "na ", "nos ", "nas ", "o ", "a ", "os ", "as ",
    ];
    loop {
        let s = sem_acento(&t);
        // "clica em" sem nada depois: a palavra de apoio sozinha não é alvo
        if apoios.iter().any(|a| s == sem_acento(a.trim_end())) {
            return String::new();
        }
        let Some(a) = apoios.iter().find(|a| s.starts_with(&sem_acento(a))) else { break };
        t = t.chars().skip(a.chars().count()).collect::<String>().trim_start().to_string();
    }
    t.trim_matches(|c: char| "\"'“”«»".contains(c)).trim().to_string()
}

/// Separa "X no campo Y" / "X em Y" pela última ocorrência do marcador.
fn dividir<'a>(t: &'a str, marcadores: &[&str]) -> (&'a str, Option<&'a str>) {
    let s = sem_acento(t);
    for m in marcadores {
        if let Some(p) = s.rfind(m) {
            // sem_acento mantém a contagem de caracteres em português comum; converte a posição por caracteres
            let antes = s[..p].chars().count();
            let depois = antes + m.chars().count();
            let ini = t.char_indices().nth(antes).map(|(i, _)| i).unwrap_or(t.len());
            let fim = t.char_indices().nth(depois).map(|(i, _)| i).unwrap_or(t.len());
            let (a, b) = (t[..ini].trim(), t[fim..].trim());
            if !a.is_empty() && !b.is_empty() {
                return (a, Some(b));
            }
        }
    }
    (t, None)
}

fn sem_prefixo<'a>(t: &'a str, s: &str, prefixos: &[&str]) -> Option<&'a str> {
    prefixos.iter().find(|p| s.starts_with(*p)).map(|p| {
        let n = p.chars().count();
        let i = t.char_indices().nth(n).map(|(i, _)| i).unwrap_or(t.len());
        t[i..].trim()
    })
}

/// Código de tecla virtual do Windows pelo nome falado ou escrito.
fn vk(nome: &str) -> Option<u16> {
    Some(match nome {
        "ctrl" | "control" | "controle" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "win" | "windows" => 0x5B,
        "enter" | "entra" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "tab" => 0x09,
        "espaco" | "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "home" | "inicio" => 0x24,
        "end" | "fim" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "cima" | "up" | "seta pra cima" => 0x26,
        "baixo" | "down" => 0x28,
        "esquerda" | "left" => 0x25,
        "direita" | "right" => 0x27,
        _ => {
            if let Some(n) = nome.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=12).contains(n)) {
                return Some(0x6F + n);
            }
            let mut c = nome.chars();
            match (c.next(), c.next()) {
                (Some(ch), None) if ch.is_ascii_alphanumeric() => ch.to_ascii_uppercase() as u16,
                _ => return None,
            }
        }
    })
}

/// "ctrl+shift+s", "ctrl s", "alt f4": todas as partes precisam ser teclas, no máximo quatro.
fn combo(t: &str) -> Option<(Vec<u16>, String)> {
    let partes: Vec<String> = sem_acento(t).replace(['+', '-'], " ").split_whitespace().map(str::to_string).collect();
    if partes.is_empty() || partes.len() > 4 {
        return None;
    }
    let vks: Option<Vec<u16>> = partes.iter().map(|p| vk(p)).collect();
    let nome = partes.iter().map(|p| if p.chars().count() == 1 { p.to_uppercase() } else { let mut c = p.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join("+");
    vks.map(|v| (v, nome))
}

/// Para o canal: as mesmas teclas que a regra entende.
pub fn combo_de(t: &str) -> Option<(Vec<u16>, String)> {
    combo(t)
}

/// Atalhos de uso diário por nome, sem passar pelo agente (F28.03: menos latência).
const ATALHOS: &[(&[&str], &str)] = &[
    (&["salva", "salvar", "salve", "salva o arquivo", "salva isso"], "ctrl s"),
    (&["desfaz", "desfazer", "desfaca", "desfaz isso"], "ctrl z"),
    (&["refaz", "refazer"], "ctrl y"),
    (&["copia", "copiar", "copie", "copia isso"], "ctrl c"),
    (&["cola", "colar", "cole", "cola aqui"], "ctrl v"),
    (&["recorta", "recortar", "recorte"], "ctrl x"),
    (&["seleciona tudo", "selecionar tudo", "seleciona todo o texto"], "ctrl a"),
    (&["nova aba", "abre uma aba", "abre uma nova aba"], "ctrl t"),
    (&["fecha a aba", "fechar aba", "fecha essa aba"], "ctrl w"),
    (&["proxima aba"], "ctrl tab"),
    (&["aba anterior"], "ctrl shift tab"),
    (&["atualiza", "atualizar", "recarrega", "recarrega a pagina", "atualiza a pagina"], "f5"),
    (&["volta", "voltar", "volta a pagina", "pagina anterior"], "alt left"),
    (&["avanca", "avancar", "proxima pagina"], "alt right"),
    (&["rola para baixo", "rola pra baixo", "desce", "desce a pagina", "desce mais"], "pagedown"),
    (&["rola para cima", "rola pra cima", "sobe", "sobe a pagina", "sobe mais"], "pageup"),
    (&["vai pro topo", "vai para o topo", "topo da pagina"], "ctrl home"),
    (&["vai pro fim", "vai para o fim", "fim da pagina", "final da pagina"], "ctrl end"),
    (&["proximo campo"], "tab"),
    (&["campo anterior"], "shift tab"),
    (&["procura", "localiza", "abre a busca"], "ctrl f"),
    (&["imprime", "imprimir"], "ctrl p"),
    (&["enter", "da enter", "confirma com enter"], "enter"),
];

/// Lê a frase. `None` quando não é um comando simples: vai ao agente ou pede para repetir.
pub fn entender(frase: &str) -> Option<Comando> {
    let t = limpar(frase);
    if t.is_empty() || t.chars().count() > MAX_FALA {
        return None;
    }
    let s = sem_acento(&t);
    let so = |opcoes: &[&str]| opcoes.contains(&s.as_str());
    if so(&["pausa", "pausar", "para", "pare", "parar", "espera", "espere", "aguarda", "segura", "stop", "pause"]) {
        return Some(Comando::Pausar);
    }
    if so(&["continua", "continue", "continuar", "retoma", "retomar", "pode continuar", "segue", "pode seguir", "resume"]) {
        return Some(Comando::Retomar);
    }
    if so(&["cancela", "cancelar", "esquece", "esquece isso", "deixa pra la", "deixa para la", "cancel"]) {
        return Some(Comando::Cancelar);
    }
    if so(&["encerra", "encerrar", "sai do modo ao vivo", "encerra o modo ao vivo", "desliga o modo ao vivo", "fecha o modo ao vivo", "fim do modo ao vivo", "tchau", "tchau orion", "terminamos"]) {
        return Some(Comando::Encerrar);
    }
    if so(&["limpa a tela", "limpa as marcas", "tira as marcas", "apaga as marcas"]) {
        return Some(Comando::LimparMarcas);
    }
    if so(&["le a tela", "o que tem na tela", "o que esta na tela", "o que tem aqui", "o que esta escrito", "le pra mim", "le para mim", "o que aparece"]) {
        return Some(Comando::Ler);
    }
    if let Some((_, c)) = ATALHOS.iter().find(|(f, _)| f.contains(&s.as_str())) {
        return combo(c).map(|(combo, nome)| Comando::Tecla { combo, nome });
    }
    for (frases, op) in [(&["minimiza", "minimizar", "minimiza a janela", "minimiza isso"][..], "minimizar"), (&["maximiza", "maximizar", "maximiza a janela"][..], "maximizar"), (&["restaura", "restaura a janela"][..], "restaurar"), (&["fecha a janela", "fecha isso", "fecha o programa", "fechar a janela"][..], "fechar")] {
        if frases.contains(&s.as_str()) {
            return Some(Comando::Janela { op, nome: None });
        }
    }
    if let Some(r) = sem_prefixo(&t, &s, &["atalho ", "aperta a tecla ", "aperte a tecla ", "tecla ", "aperta as teclas "]) {
        return combo(r).map(|(combo, nome)| Comando::Tecla { combo, nome });
    }
    // "aperta Enter" e "aperta ctrl s" são teclas; "aperta Salvar" é clique
    if let Some(r) = sem_prefixo(&t, &s, &["aperta ", "aperte ", "pressiona ", "pressione "]) {
        if let Some((combo, nome)) = combo(r) {
            return Some(Comando::Tecla { combo, nome });
        }
    }
    for (prefixos, op) in [(&["minimiza o ", "minimiza a ", "minimiza "][..], "minimizar"), (&["maximiza o ", "maximiza a ", "maximiza "][..], "maximizar"), (&["fecha o ", "fecha a ", "fecha "][..], "fechar")] {
        if let Some(r) = sem_prefixo(&t, &s, prefixos) {
            let n = r.trim().to_string();
            if !n.is_empty() {
                return Some(Comando::Janela { op, nome: Some(n) });
            }
        }
    }
    for (prefixos, tipo) in [(&["circula ", "faz um circulo em ", "faz um circulo no ", "faz um circulo na ", "circula o ", "circula a "][..], "circulo"), (&["destaca ", "realca ", "grifa ", "marca bem "][..], "destaque"), (&["aponta para ", "aponta pra ", "aponta pro ", "aponta o ", "aponta a "][..], "seta")] {
        if let Some(r) = sem_prefixo(&t, &s, prefixos) {
            let a = alvo(r);
            if !a.is_empty() {
                return Some(Comando::Desenhar { tipo, alvo: a });
            }
        }
    }
    if let Some(r) = sem_prefixo(&t, &s, &["me mostra onde fica ", "me mostra onde esta ", "mostra onde fica ", "mostra onde esta ", "onde fica ", "onde esta ", "cade ", "me ensina onde fica "]) {
        let a = alvo(r);
        return (!a.is_empty()).then_some(Comando::Apontar { alvo: a });
    }
    if let Some(r) = sem_prefixo(&t, &s, &["clica ", "clique ", "clicar ", "aperta ", "aperte ", "apertar ", "pressiona ", "pressione ", "toca ", "toque ", "click "]) {
        let a = alvo(r);
        return (!a.is_empty()).then_some(Comando::Clicar { alvo: a });
    }
    if let Some(r) = sem_prefixo(&t, &s, &["vai para ", "vai pra ", "muda para ", "muda pra ", "troca para ", "troca pra ", "volta para ", "volta pro ", "volta pra ", "mostra a janela ", "vai pro "]) {
        let n = alvo(r.trim_start_matches(|c: char| c.is_whitespace()));
        let n = ["janela do ", "janela da ", "janela de ", "janela "].iter().find_map(|p| n.strip_prefix(p)).unwrap_or(&n).trim().to_string();
        return (!n.is_empty()).then_some(Comando::TrocarJanela { nome: n });
    }
    if let Some(r) = sem_prefixo(&t, &s, &["abre ", "abra ", "abrir ", "open "]) {
        let a = alvo(r);
        return (!a.is_empty()).then_some(Comando::Abrir { alvo: a });
    }
    if let Some(r) = sem_prefixo(&t, &s, &["digita ", "digite ", "digitar ", "escreve ", "escreva ", "escrever ", "type "]) {
        let (texto, campo) = dividir(r, &[" no campo ", " na caixa de ", " na caixa ", " na barra de ", " na barra "]);
        let texto = texto.trim_matches(|c: char| "\"'“”".contains(c)).to_string();
        if texto.is_empty() {
            return None;
        }
        let campo = campo.map(alvo).filter(|c| !c.is_empty());
        return Some(Comando::Digitar { texto, campo });
    }
    if let Some(r) = sem_prefixo(&t, &s, &["seleciona ", "selecione ", "selecionar ", "escolhe ", "escolha ", "escolher ", "marca a opcao ", "select "]) {
        let (opcao, lista) = dividir(r, &[" na lista ", " no menu ", " em ", " no ", " na "]);
        let opcao = alvo(opcao);
        if opcao.is_empty() {
            return None;
        }
        return Some(Comando::Selecionar { opcao, lista: lista.map(alvo).filter(|l| !l.is_empty()) });
    }
    None
}

/// O trecho parcial já tem um comando que pode rodar? Só os reversíveis; os outros esperam o fim da fala.
pub fn entender_parcial(frase: &str) -> Option<Comando> {
    entender(frase).filter(Comando::reversivel)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn c(f: &str) -> Option<Comando> {
        entender(f)
    }

    #[test]
    fn controle_da_sessao() {
        assert_eq!(c("Pausa."), Some(Comando::Pausar));
        assert_eq!(c("Orion, para!"), Some(Comando::Pausar));
        assert_eq!(c("pode continuar"), Some(Comando::Retomar));
        assert_eq!(c("Esquece isso"), Some(Comando::Cancelar));
        assert_eq!(c("encerra o modo ao vivo"), Some(Comando::Encerrar));
    }

    #[test]
    fn clicar_e_abrir_tiram_o_apoio() {
        assert_eq!(c("clica em Salvar"), Some(Comando::Clicar { alvo: "Salvar".into() }));
        assert_eq!(c("Clique no botão \"Enviar arquivo\", por favor"), Some(Comando::Clicar { alvo: "Enviar arquivo".into() }));
        assert_eq!(c("aperta OK"), Some(Comando::Clicar { alvo: "OK".into() }));
        assert_eq!(c("abre o Bloco de Notas"), Some(Comando::Abrir { alvo: "Bloco de Notas".into() }));
        assert_eq!(c("clica em"), None);
    }

    #[test]
    fn digitar_com_e_sem_campo() {
        assert_eq!(c("digita bom dia"), Some(Comando::Digitar { texto: "bom dia".into(), campo: None }));
        assert_eq!(c("escreve relatório de vendas no campo Assunto"), Some(Comando::Digitar { texto: "relatório de vendas".into(), campo: Some("Assunto".into()) }));
    }

    #[test]
    fn selecionar_trocar_e_apontar() {
        assert_eq!(c("seleciona Arial na lista Fonte"), Some(Comando::Selecionar { opcao: "Arial".into(), lista: Some("Fonte".into()) }));
        assert_eq!(c("escolhe Retrato"), Some(Comando::Selecionar { opcao: "Retrato".into(), lista: None }));
        assert_eq!(c("vai para o Excel"), Some(Comando::TrocarJanela { nome: "Excel".into() }));
        assert_eq!(c("muda para a janela do Explorer"), Some(Comando::TrocarJanela { nome: "Explorer".into() }));
        assert_eq!(c("onde fica o botão Exportar?"), Some(Comando::Apontar { alvo: "Exportar".into() }));
        assert_eq!(c("o que tem na tela"), Some(Comando::Ler));
    }

    #[test]
    fn pedido_longo_ou_aberto_vai_ao_agente() {
        assert_eq!(c("monta uma tabela com as vendas do mês e manda pro João"), None);
        assert_eq!(c(&"clica em ".repeat(60)), None);
        assert_eq!(c(""), None);
    }

    #[test]
    fn atalhos_e_janela_sem_agente() {
        assert_eq!(c("salva"), Some(Comando::Tecla { combo: vec![0x11, 0x53], nome: "Ctrl+S".into() }));
        assert_eq!(c("seleciona tudo"), Some(Comando::Tecla { combo: vec![0x11, 0x41], nome: "Ctrl+A".into() }));
        assert_eq!(c("aperta Enter"), Some(Comando::Tecla { combo: vec![0x0D], nome: "Enter".into() }));
        assert_eq!(c("atalho ctrl+shift+s"), Some(Comando::Tecla { combo: vec![0x11, 0x10, 0x53], nome: "Ctrl+Shift+S".into() }));
        assert_eq!(c("aperta Salvar"), Some(Comando::Clicar { alvo: "Salvar".into() }), "nome de botão continua clique");
        assert_eq!(c("rola para baixo"), Some(Comando::Tecla { combo: vec![0x22], nome: "Pagedown".into() }));
        assert_eq!(c("minimiza"), Some(Comando::Janela { op: "minimizar", nome: None }));
        assert_eq!(c("fecha o Bloco de Notas"), Some(Comando::Janela { op: "fechar", nome: Some("Bloco de Notas".into()) }));
        assert_eq!(c("fecha o modo ao vivo"), Some(Comando::Encerrar));
        assert_eq!(c("atalho ctrl banana"), None);
        assert_eq!(c("circula o botão Salvar"), Some(Comando::Desenhar { tipo: "circulo", alvo: "Salvar".into() }));
        assert_eq!(c("destaca Total"), Some(Comando::Desenhar { tipo: "destaque", alvo: "Total".into() }));
    }

    #[test]
    fn so_reversivel_roda_em_trecho_parcial() {
        assert_eq!(entender_parcial("para"), Some(Comando::Pausar));
        assert_eq!(entender_parcial("onde fica Salvar"), Some(Comando::Apontar { alvo: "Salvar".into() }));
        assert_eq!(entender_parcial("clica em Enviar"), None, "clicar espera o fim da frase");
        assert_eq!(entender_parcial("digita oi"), None);
    }
}
