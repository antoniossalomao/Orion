//! Parte pura de `app_ler` e `app_agir`: o que é uma janela e um item, quais janelas ficam fora de
//! alcance e como achar o item que foi aprovado. Sem Windows aqui, para os testes rodarem em qualquer
//! sistema.

/// Itens mostrados por leitura; o resto sai com `a_partir` ou `busca`.
pub const MAX_ITENS: usize = 80;
/// Texto solto da janela (rótulos, mensagens) mostrado por leitura.
pub const MAX_TEXTO: usize = 4000;
const MAX_ROTULO: usize = 80;
const MAX_VALOR: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Janela {
    pub hwnd: isize,
    pub pid: u32,
    pub titulo: String,
    /// Executável sem caminho nem extensão, em minúsculas ("notepad").
    pub programa: String,
    pub classe: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    /// "botao", "campo", "lista"... (ver `tipo_do_controle`).
    pub tipo: &'static str,
    /// Nome cru, como o programa informa.
    pub nome: String,
    pub valor: Option<String>,
    pub senha: bool,
    pub so_leitura: bool,
    pub desativado: bool,
    pub fora_da_tela: bool,
    pub marcado: Option<bool>,
    pub selecionado: bool,
    pub aberto: Option<bool>,
    /// Posição na tela em pixels físicos: `[esquerda, topo, largura, altura]` (F28.10: o modo ao vivo aponta
    /// para o item antes de agir). `None` quando o programa não informa.
    pub retangulo: Option<[i32; 4]>,
}

/// Tipo do controle do UI Automation (`UIA_*ControlTypeId`) que vira item numerado; `None` para o que é
/// só moldura ou texto.
pub fn tipo_do_controle(id: i32) -> Option<&'static str> {
    Some(match id {
        50000 | 50031 => "botao",
        50002 => "caixa",
        50003 => "lista",
        50004 => "campo",
        50005 => "link",
        50007 | 50024 | 50029 => "item",
        50011 => "menu",
        50013 => "opcao",
        50015 | 50016 => "ajuste",
        50019 => "aba",
        50030 => "documento",
        50035 => "coluna",
        _ => return None,
    })
}

/// Uma linha, sem quebras nem caracteres de controle, com no máximo `n` caracteres.
fn curto(t: &str, n: usize) -> String {
    let t = t.split(|c: char| c.is_whitespace() || c.is_control()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    if t.chars().count() > n {
        t.chars().take(n - 1).chain(std::iter::once('…')).collect()
    } else {
        t
    }
}

impl Item {
    /// Nome mostrado ao modelo e no cartão de aprovação. Aspas angulares saem para o nome não fingir
    /// que a linha acabou.
    pub fn rotulo(&self) -> String {
        curto(&self.nome.replace(['«', '»'], "\""), MAX_ROTULO)
    }

    pub fn linha(&self, numero: usize) -> String {
        let mut l = format!("{numero} {} «{}»", self.tipo, self.rotulo());
        if self.senha {
            l.push_str(" (senha: não leio nem digito)");
        } else if let Some(v) = &self.valor {
            l.push_str(&if v.is_empty() { " (vazio)".to_string() } else { format!(" (valor: {})", curto(v, MAX_VALOR)) });
        }
        if let Some(m) = self.marcado {
            l.push_str(if m { " (marcado)" } else { " (desmarcado)" });
        }
        if self.selecionado {
            l.push_str(" (selecionado)");
        }
        if let Some(a) = self.aberto {
            l.push_str(if a { " (aberto)" } else { " (fechado)" });
        }
        if self.so_leitura {
            l.push_str(" [só leitura]");
        }
        if self.desativado {
            l.push_str(" [desativado]");
        }
        if self.fora_da_tela {
            l.push_str(" [fora da tela]");
        }
        l
    }

    /// Campo onde o Orion nunca digita: senha, código de uso único e cartão
    /// (o mesmo limite do navegador guiado).
    pub fn sensivel(&self) -> bool {
        let n = sem_acento(&self.nome);
        self.senha
            || ["senha", "password", "passcode", "cvv", "cvc", "numero do cartao", "card number", "codigo de seguranca", "security code", "codigo de verificacao", "verification code"]
                .iter()
                .any(|m| n.contains(m))
    }
}

pub fn sem_acento(t: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    t.to_lowercase().nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect()
}

/// Programas do Windows que mostram notificação, bloqueio, credencial ou o menu Iniciar.
const PROGRAMAS_DO_SISTEMA: &[&str] = &[
    "shellexperiencehost", "shellhost", "startmenuexperiencehost", "searchhost", "searchapp", "searchui", "lockapp", "logonui",
    "consent", "credentialuibroker", "credentialenrollmentmanager", "textinputhost", "sechealthui", "securityhealthhost",
];
/// Gerenciadores de senha: ficam fora mesmo que a lista das Configurações mude.
const COFRES: &[&str] = &["keepass", "1password", "bitwarden", "lastpass", "authy", "dashlane", "protonpass", "nordpass"];

/// Por que esta janela fica fora de alcance, para ler e para agir; `None` se pode.
///
/// As do Orion e as de notificação ficam fora para o modelo não aprovar os próprios pedidos
/// (REGRAS.md: confirmação fora de banda).
pub fn janela_proibida(j: &Janela, meu_pid: u32, excluidos: &[String]) -> Option<&'static str> {
    let p = j.programa.as_str();
    if j.pid == meu_pid || p.starts_with("orion") {
        return Some("janela do próprio Orion: as aprovações e as Configurações são só suas");
    }
    // `Windows.UI.Core.CoreWindow` solta é casca do sistema (notificação, Central de Ações, Iniciar): os
    // apps da loja aparecem dentro de `ApplicationFrameWindow`
    if PROGRAMAS_DO_SISTEMA.contains(&p) || j.classe == "Windows.UI.Core.CoreWindow" {
        return Some("janela do sistema (notificação, menu Iniciar, bloqueio ou credencial)");
    }
    // do explorer só as janelas de pasta: a barra de tarefas, a central e o "Executar" ficam fora
    if p == "explorer" && !matches!(j.classe.as_str(), "CabinetWClass" | "ExploreWClass") {
        return Some("casca do Windows (barra de tarefas, notificações ou Executar)");
    }
    if COFRES.iter().any(|c| p.starts_with(c)) || excluidos.iter().any(|e| !e.is_empty() && p == e.as_str()) {
        return Some("programa excluído (gerenciador de senhas ou lista das Configurações)");
    }
    if crate::screen_memory::janela_privada(&j.titulo) {
        return Some("janela privada do navegador");
    }
    None
}

/// No modo ao vivo com acesso total (F28), só o próprio Orion fica de fora: a pílula e as marcas não podem
/// virar o alvo de "clica aqui", e o modelo não aprova os pedidos do chat.
pub fn fora_do_acesso_total(j: &Janela, meu_pid: u32) -> Option<&'static str> {
    (j.pid == meu_pid || j.programa.starts_with("orion")).then_some("janela do próprio Orion")
}

/// Botão de aprovação do Orion visto por outro programa (cartão do Telegram, celular espelhado).
pub fn botao_de_aprovacao(j: &Janela, item: &Item) -> bool {
    let n = item.nome.to_lowercase();
    n.contains("✅ aprovar") || ((j.programa.contains("telegram") || j.titulo.to_lowercase().contains("telegram")) && (n.contains("aprovar") || n.contains("approve")))
}

/// Acha a única janela pelo pedaço do título (e pelo programa, se vier). Título igual por inteiro ganha
/// de pedaço; mais de uma janela não age (como `controlar_janela`).
pub fn achar_janela<'a>(janelas: &'a [Janela], titulo: &str, programa: &str) -> Result<&'a Janela, String> {
    let (t, p) = (titulo.trim().to_lowercase(), crate::screen_memory::nome_de_app(programa));
    if t.is_empty() && p.is_empty() {
        return Err("informe parte do título da janela ou o programa".into());
    }
    let achadas: Vec<&Janela> = janelas.iter().filter(|j| j.titulo.to_lowercase().contains(&t) && (p.is_empty() || j.programa == p)).collect();
    let exatas: Vec<&Janela> = achadas.iter().copied().filter(|j| !t.is_empty() && j.titulo.to_lowercase() == t).collect();
    match (achadas.as_slice(), exatas.as_slice()) {
        ([], _) => Err("janela não encontrada: use app_ler sem janela para ver as abertas, ou abra o programa com abrir_app".into()),
        ([j], _) | (_, [j]) => Ok(j),
        (v, _) => Err(format!("mais de uma janela: seja específico ({})", v.iter().take(8).map(|j| format!("{} | {}", j.programa, curto(&j.titulo, 60))).collect::<Vec<_>>().join("; "))),
    }
}

/// Posição (a partir de 0) do item aprovado. O número só vale se o nome ainda bate; se a janela mudou,
/// aceita o item de mesmo nome quando ele é o único. Assim o que roda é o que estava no cartão
/// (REGRAS.md: só se aprova o que se vê inteiro).
pub fn localizar(itens: &[Item], numero: i64, rotulo: &str) -> Result<usize, String> {
    let alvo = curto(&rotulo.replace(['«', '»'], "\""), MAX_ROTULO);
    let bate = |i: &Item| i.rotulo() == alvo;
    if let Some(n) = usize::try_from(numero).ok().and_then(|n| n.checked_sub(1)) {
        if itens.get(n).is_some_and(bate) {
            return Ok(n);
        }
    }
    if alvo.is_empty() {
        return Err("esse item não tem nome e a janela mudou: leia de novo com app_ler".into());
    }
    let mesmos: Vec<usize> = itens.iter().enumerate().filter(|(_, i)| bate(i)).map(|(n, _)| n).collect();
    match mesmos.as_slice() {
        [n] => Ok(*n),
        [] => Err(format!("o item {numero} «{alvo}» não está mais na janela: leia de novo com app_ler")),
        _ => Err(format!("a janela mudou e há {} itens «{alvo}»: leia de novo com app_ler", mesmos.len())),
    }
}

/// Linhas numeradas de uma página da leitura e quantos itens ficaram de fora. O número é a posição na
/// janela inteira, então `busca` e `a_partir` não mudam a numeração.
pub fn linhas(itens: &[Item], busca: &str, a_partir: usize) -> (Vec<String>, usize) {
    let b = sem_acento(busca.trim());
    let casam: Vec<(usize, &Item)> =
        itens.iter().enumerate().filter(|(n, i)| n + 1 >= a_partir && (b.is_empty() || sem_acento(&i.nome).contains(&b))).collect();
    let resto = casam.len().saturating_sub(MAX_ITENS);
    (casam.into_iter().take(MAX_ITENS).map(|(n, i)| i.linha(n + 1)).collect(), resto)
}

/// Junta os textos soltos sem repetir vizinhos nem o que já é nome de item.
pub fn texto_solto(textos: &[String], itens: &[Item]) -> String {
    let nomes: std::collections::HashSet<&str> = itens.iter().map(|i| i.nome.trim()).collect();
    let mut out: Vec<String> = vec![];
    let mut total = 0;
    for t in textos {
        let t = curto(t, 400);
        if t.is_empty() || nomes.contains(t.as_str()) || out.last() == Some(&t) {
            continue;
        }
        total += t.chars().count() + 1;
        if total > MAX_TEXTO {
            out.push("…".into());
            break;
        }
        out.push(t);
    }
    out.join("\n")
}

#[cfg(test)]
mod testes {
    use super::*;

    fn janela(programa: &str, titulo: &str, classe: &str) -> Janela {
        Janela { hwnd: 1, pid: 10, titulo: titulo.into(), programa: programa.into(), classe: classe.into() }
    }
    fn item(tipo: &'static str, nome: &str) -> Item {
        Item { tipo, nome: nome.into(), ..Default::default() }
    }

    #[test]
    fn aprovacao_e_segredo_ficam_fora_de_alcance() {
        for j in [
            janela("orion", "Orion", "Window"),
            janela("orion-setup", "Instalar", "Window"),
            janela("shellexperiencehost", "Nova notificação", "Windows.UI.Core.CoreWindow"),
            janela("qualquer", "Central", "Windows.UI.Core.CoreWindow"),
            janela("explorer", "Barra", "Shell_TrayWnd"),
            janela("explorer", "Executar", "#32770"),
            janela("consent", "Controle de Conta", "x"),
            janela("keepassxc", "senhas", "x"),
            janela("banco", "Meu banco", "x"),
            janela("msedge", "Nova guia - [InPrivate]", "Chrome_WidgetWin_1"),
        ] {
            assert!(janela_proibida(&j, 99, &["banco".into()]).is_some(), "{j:?}");
        }
        assert!(janela_proibida(&janela("renomeado", "x", "x"), 10, &[]).is_some(), "o próprio processo");
        for j in [
            janela("notepad", "Sem título - Bloco de Notas", "Notepad"),
            janela("explorer", "Downloads", "CabinetWClass"),
            janela("applicationframehost", "Calculadora", "ApplicationFrameWindow"),
            janela("code", "Orion - Visual Studio Code", "Chrome_WidgetWin_1"),
        ] {
            assert_eq!(janela_proibida(&j, 99, &[]), None, "{j:?}");
        }
    }

    #[test]
    fn botao_aprovar_do_telegram_nao_e_clicavel() {
        let t = janela("telegram", "Orion Bot", "Qt");
        assert!(botao_de_aprovacao(&t, &item("botao", "✅ Aprovar")));
        assert!(botao_de_aprovacao(&janela("chrome", "Telegram Web", "x"), &item("botao", "Aprovar")));
        assert!(botao_de_aprovacao(&janela("phoneexperiencehost", "Celular", "x"), &item("botao", "✅ Aprovar")));
        assert!(!botao_de_aprovacao(&t, &item("botao", "Enviar")));
        assert!(!botao_de_aprovacao(&janela("excel", "Notas", "x"), &item("botao", "Aprovar")));
    }

    #[test]
    fn janela_ambigua_nao_age() {
        let js = [janela("notepad", "a.txt - Bloco de Notas", "x"), janela("notepad", "aa.txt - Bloco de Notas", "x"), janela("code", "a.txt - Code", "x")];
        assert!(achar_janela(&js, "bloco", "").unwrap_err().starts_with("mais de uma janela"));
        assert_eq!(achar_janela(&js, "A.TXT", "Code.exe").unwrap().programa, "code");
        assert_eq!(achar_janela(&js, "a.txt - bloco de notas", "").unwrap().titulo, js[0].titulo);
        assert!(achar_janela(&js, "xyz", "").is_err());
        assert!(achar_janela(&js, " ", "").is_err());
    }

    #[test]
    fn so_age_no_item_que_estava_no_cartao() {
        let itens = [item("botao", "Salvar"), item("botao", "Excluir"), item("botao", "Excluir"), item("botao", "")];
        assert_eq!(localizar(&itens, 1, "Salvar"), Ok(0));
        assert_eq!(localizar(&itens, 3, "Excluir"), Ok(2));
        // mudou de lugar: o único com o mesmo nome serve; repetido ou sumido, não
        assert_eq!(localizar(&itens, 2, "Salvar"), Ok(0));
        assert!(localizar(&itens, 1, "Excluir").is_err());
        assert!(localizar(&itens, 1, "Cancelar").is_err());
        assert_eq!(localizar(&itens, 4, ""), Ok(3));
        assert!(localizar(&itens, 1, "").is_err());
        assert!(localizar(&itens, 0, "Cancelar").is_err());
        assert!(localizar(&itens, -5, "Cancelar").is_err());
    }

    #[test]
    fn senha_nao_aparece_e_nao_recebe_texto() {
        let s = Item { tipo: "campo", nome: "Chave".into(), senha: true, valor: Some("segredo".into()), ..Default::default() };
        assert!(s.sensivel() && !s.linha(1).contains("segredo"));
        assert!(item("campo", "Número do Cartão").sensivel());
        assert!(item("campo", "Código de segurança").sensivel());
        assert!(!item("campo", "Nome").sensivel());
    }

    #[test]
    fn linha_cabe_em_uma_linha_e_a_numeracao_nao_muda_com_a_busca() {
        let i = Item { tipo: "caixa", nome: "Quebra\nautomática » 9 botao «x»".into(), marcado: Some(true), desativado: true, ..Default::default() };
        assert_eq!(i.linha(2), "2 caixa «Quebra automática \" 9 botao \"x\"» (marcado) [desativado]");
        let muitos: Vec<Item> = (1..=100).map(|n| item("item", &format!("Opção {n}"))).collect();
        let (l, resto) = linhas(&muitos, "", 1);
        assert_eq!((l.len(), resto), (MAX_ITENS, 20));
        assert_eq!(linhas(&muitos, "opcao 57", 1).0, ["57 item «Opção 57»"]);
        assert_eq!(linhas(&muitos, "", 99).0.len(), 2);
    }

    #[test]
    fn texto_solto_nao_repete() {
        let t = ["Olá".to_string(), "Olá".into(), "Salvar".into(), " fim ".into()];
        assert_eq!(texto_solto(&t, &[item("botao", "Salvar")]), "Olá\nfim");
    }
}
