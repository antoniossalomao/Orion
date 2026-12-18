//! Terminal ao vivo do painel do chat (F11.02): a tela que a janela desenha e as teclas que ela manda.
//!
//! O PowerShell roda no processo principal, num pseudo-console (ConPTY). Esta parte só interpreta os bytes
//! que ele devolve (cores ANSI, cursor, tela alternativa, rolagem) com o `vt100` e transforma cada tecla em
//! bytes do jeito que um terminal manda. Nada aqui passa pelo modelo (REGRAS.md: terminal ao vivo é você
//! digitando; o Orion não escreve nele).
use std::num::NonZeroU16;

/// Linhas guardadas para rolar para cima.
pub const ROLAGEM: usize = 5000;
/// Fonte do terminal: Geist Mono tem avanço de 0,6 em; em 12 px, 7,2 px por coluna.
pub const FONTE_PX: f64 = 12.0;
pub const COLUNA_PX: f64 = FONTE_PX * 0.6;
pub const LINHA_PX: f64 = 17.0;

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap_or(NonZeroU16::MIN)
}

/// Tela nova do tamanho pedido.
pub fn nova_tela(cols: u16, rows: u16) -> vt100::Parser {
    vt100::Parser::new(nz(rows), nz(cols), ROLAGEM)
}

/// Muda o tamanho da tela (o pseudo-console muda junto, pela rota).
pub fn redimensionar(p: &mut vt100::Parser, cols: u16, rows: u16) {
    p.screen_mut().set_size(nz(rows), nz(cols));
}

/// Colunas e linhas que cabem numa área em pixels (descontado o respiro interno).
pub fn cabe(largura: f64, altura: f64) -> (u16, u16) {
    let cols = ((largura - 20.0).max(0.0) / COLUNA_PX).floor() as u16;
    let rows = ((altura - 16.0).max(0.0) / LINHA_PX).floor() as u16;
    (cols.clamp(20, 500), rows.clamp(5, 200))
}

/// Paleta das 16 cores ANSI no fundo grafite do Orion. O amarelo do terminal vira uma terracota apagada
/// (o amarelo vivo destoa do app); o azul puxa para o azul petróleo do acento.
const PALETA: [&str; 16] = [
    "#1b1f24", "#e06c75", "#7ec9a4", "#c99273", "#5b9faa", "#b48ead", "#5fb3b3", "#c9d1d9", "#5c6773", "#f0868f", "#98dcb9", "#dba58a", "#7bb8c2", "#c9a6c2", "#7fcaca", "#f2f5f8",
];

/// Cor CSS de uma cor do terminal (`None` = a padrão do tema).
pub fn cor(c: vt100::Color) -> Option<String> {
    match c {
        vt100::Color::Default => None,
        vt100::Color::Idx(i) if i < 16 => Some(PALETA[i as usize].to_string()),
        vt100::Color::Idx(i) if i < 232 => {
            let n = i - 16;
            let nivel = |v: u8| if v == 0 { 0 } else { 55 + 40 * v as u16 };
            Some(format!("#{:02x}{:02x}{:02x}", nivel(n / 36), nivel((n / 6) % 6), nivel(n % 6)))
        }
        vt100::Color::Idx(i) => {
            let v = 8 + 10 * (i - 232) as u16;
            Some(format!("#{v:02x}{v:02x}{v:02x}"))
        }
        vt100::Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
    }
}

/// Um trecho da linha com o mesmo estilo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trecho {
    pub texto: String,
    /// Estilo CSS em linha (vazio = padrão).
    pub estilo: String,
    /// O cursor está neste trecho (sempre de um caractere).
    pub cursor: bool,
}

#[derive(PartialEq, Eq, Clone)]
struct Atributos {
    fg: vt100::Color,
    bg: vt100::Color,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    inverse: bool,
}

impl Atributos {
    fn de(c: &vt100::Cell) -> Self {
        Self { fg: c.fgcolor(), bg: c.bgcolor(), bold: c.bold(), dim: c.dim(), italic: c.italic(), underline: c.underline(), inverse: c.inverse() }
    }

    fn css(&self) -> String {
        let (mut fg, mut bg) = (cor(self.fg), cor(self.bg));
        if self.inverse {
            std::mem::swap(&mut fg, &mut bg);
            fg = Some(fg.unwrap_or_else(|| "#0d1014".into()));
            bg = Some(bg.unwrap_or_else(|| "#c9d1d9".into()));
        }
        let mut s = String::new();
        if let Some(f) = fg {
            s.push_str(&format!("color:{f};"));
        }
        if let Some(b) = bg {
            s.push_str(&format!("background:{b};"));
        }
        if self.bold {
            s.push_str("font-weight:600;");
        }
        if self.dim {
            s.push_str("opacity:.6;");
        }
        if self.italic {
            s.push_str("font-style:italic;");
        }
        if self.underline {
            s.push_str("text-decoration:underline;");
        }
        s
    }
}

/// A tela como linhas de trechos, prontas para desenhar. O cursor aparece só quando o shell o mostra e a
/// tela não está rolada para cima.
pub fn linhas(t: &vt100::Screen) -> Vec<Vec<Trecho>> {
    let (rows, cols) = t.size();
    let (rows, cols) = (rows.get(), cols.get());
    let (cr, cc) = t.cursor_position();
    let mostrar_cursor = !t.hide_cursor() && t.scrollback() == 0;
    let mut out = Vec::with_capacity(rows as usize);
    for r in 0..rows {
        let mut linha: Vec<Trecho> = vec![];
        let mut atual: Option<(Atributos, String)> = None;
        let fechar = |atual: &mut Option<(Atributos, String)>, linha: &mut Vec<Trecho>| {
            if let Some((a, texto)) = atual.take() {
                linha.push(Trecho { texto, estilo: a.css(), cursor: false });
            }
        };
        for c in 0..cols {
            let Some(cel) = t.cell(r, c) else { continue };
            if cel.is_wide_continuation() {
                continue;
            }
            let conteudo = if cel.has_contents() { cel.contents() } else { " " };
            let a = Atributos::de(cel);
            if mostrar_cursor && r == cr && c == cc {
                fechar(&mut atual, &mut linha);
                linha.push(Trecho { texto: conteudo.to_string(), estilo: a.css(), cursor: true });
                continue;
            }
            match &mut atual {
                Some((aa, texto)) if *aa == a => texto.push_str(conteudo),
                _ => {
                    fechar(&mut atual, &mut linha);
                    atual = Some((a, conteudo.to_string()));
                }
            }
        }
        fechar(&mut atual, &mut linha);
        // espaços padrão no fim não precisam ir para a tela
        if let Some(u) = linha.last_mut() {
            if u.estilo.is_empty() && !u.cursor {
                let n = u.texto.trim_end_matches(' ').len();
                u.texto.truncate(n);
            }
        }
        linha.retain(|t| !t.texto.is_empty() || t.cursor);
        out.push(linha);
    }
    out
}

/// Tecla como a janela entrega (nome do `KeyboardEvent.key`) e os modificadores.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Parâmetro xterm dos modificadores (`1` = nenhum).
fn param(m: Mods) -> u8 {
    1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8
}

fn seta(letra: char, m: Mods, app_cursor: bool) -> Vec<u8> {
    let p = param(m);
    if p > 1 {
        format!("\x1b[1;{p}{letra}").into_bytes()
    } else if app_cursor {
        format!("\x1bO{letra}").into_bytes()
    } else {
        format!("\x1b[{letra}").into_bytes()
    }
}

fn til(n: u8, m: Mods) -> Vec<u8> {
    let p = param(m);
    if p > 1 {
        format!("\x1b[{n};{p}~").into_bytes()
    } else {
        format!("\x1b[{n}~").into_bytes()
    }
}

/// O que fazer com uma tecla no terminal ao vivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Acao {
    /// Bytes para o shell.
    Enviar(Vec<u8>),
    /// Colar a área de transferência (Ctrl+V ou Ctrl+Shift+V).
    Colar,
    /// Copiar a seleção da tela (Ctrl+Shift+C).
    Copiar,
    /// Tecla que o terminal não usa: a janela segue com ela.
    Ignorar,
}

/// Converte a tecla (`key` do navegador, como `"a"`, `"Enter"`, `"ArrowUp"`) no que o terminal manda.
/// AltGr chega como Ctrl+Alt e vale como o caractere.
pub fn tecla(key: &str, m: Mods, app_cursor: bool) -> Acao {
    let altgr = m.ctrl && m.alt;
    let mut chars = key.chars();
    let unico = match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    };
    if let Some(c) = unico {
        if m.ctrl && !m.alt {
            let l = c.to_ascii_lowercase();
            if m.shift && l == 'c' {
                return Acao::Copiar;
            }
            if l == 'v' {
                return Acao::Colar;
            }
            return match c {
                'a'..='z' | 'A'..='Z' => Acao::Enviar(vec![(l as u8) & 0x1f]),
                '@' | ' ' | '2' => Acao::Enviar(vec![0]),
                '[' | '3' => Acao::Enviar(vec![0x1b]),
                '\\' | '4' => Acao::Enviar(vec![0x1c]),
                ']' | '5' => Acao::Enviar(vec![0x1d]),
                '^' | '6' => Acao::Enviar(vec![0x1e]),
                '_' | '-' | '7' => Acao::Enviar(vec![0x1f]),
                '?' | '8' => Acao::Enviar(vec![0x7f]),
                _ => Acao::Ignorar,
            };
        }
        let mut b = Vec::with_capacity(5);
        if m.alt && !altgr {
            b.push(0x1b);
        }
        let mut tmp = [0u8; 4];
        b.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
        return Acao::Enviar(b);
    }
    Acao::Enviar(match key {
        "Enter" => if m.alt { b"\x1b\r".to_vec() } else { b"\r".to_vec() },
        "Backspace" if m.ctrl => vec![0x08],
        "Backspace" if m.alt => vec![0x1b, 0x7f],
        "Backspace" => vec![0x7f],
        "Tab" if m.shift => b"\x1b[Z".to_vec(),
        "Tab" => b"\t".to_vec(),
        "Escape" => vec![0x1b],
        "ArrowUp" => seta('A', m, app_cursor),
        "ArrowDown" => seta('B', m, app_cursor),
        "ArrowRight" => seta('C', m, app_cursor),
        "ArrowLeft" => seta('D', m, app_cursor),
        "Home" => seta('H', m, app_cursor),
        "End" => seta('F', m, app_cursor),
        "Insert" if m.shift && !m.ctrl => return Acao::Colar,
        "Insert" => til(2, m),
        "Delete" => til(3, m),
        "PageUp" => til(5, m),
        "PageDown" => til(6, m),
        "F1" => if param(m) > 1 { format!("\x1b[1;{}P", param(m)).into_bytes() } else { b"\x1bOP".to_vec() },
        "F2" => if param(m) > 1 { format!("\x1b[1;{}Q", param(m)).into_bytes() } else { b"\x1bOQ".to_vec() },
        "F3" => if param(m) > 1 { format!("\x1b[1;{}R", param(m)).into_bytes() } else { b"\x1bOR".to_vec() },
        "F4" => if param(m) > 1 { format!("\x1b[1;{}S", param(m)).into_bytes() } else { b"\x1bOS".to_vec() },
        "F5" => til(15, m),
        "F6" => til(17, m),
        "F7" => til(18, m),
        "F8" => til(19, m),
        "F9" => til(20, m),
        "F10" => til(21, m),
        "F11" => til(23, m),
        "F12" => til(24, m),
        _ => return Acao::Ignorar,
    })
}

/// Texto de exemplo das cenas de prévia (`--screen=ctx-terminal`), sem processo principal.
pub const PREVIA: &str = "\x1b[38;5;245mWindows PowerShell\r\nCopyright (C) Microsoft Corporation. Todos os direitos reservados.\x1b[0m\r\n\r\n\
PS C:\\Projetos\\Orion> cargo test -p orion-term\r\n\x1b[1m\x1b[32m   Compiling\x1b[0m orion-term v0.1.0\r\n\
\x1b[1m\x1b[32m    Finished\x1b[0m test [unoptimized] in 3.12s\r\n     Running unittests src/lib.rs\r\n\r\nrunning 5 tests\r\n\
test tests::roda_o_que_foi_digitado_e_devolve_a_saida ... \x1b[32mok\x1b[0m\r\ntest tests::shell_que_sai_entrega_o_codigo_e_some ... \x1b[32mok\x1b[0m\r\n\r\n\
test result: \x1b[32mok\x1b[0m. 5 passed; 0 failed\r\n\r\n\x1b[33mAVISO: 1 aviso de compilação\x1b[0m\r\nPS C:\\Projetos\\Orion> ";

#[cfg(test)]
mod tests {
    use super::*;

    fn texto(l: &[Trecho]) -> String {
        l.iter().map(|t| t.texto.as_str()).collect()
    }

    #[test]
    fn cores_e_texto_viram_trechos() {
        let mut p = nova_tela(40, 5);
        p.process(b"ab\x1b[31mvermelho\x1b[0m fim");
        let l = linhas(p.screen());
        assert_eq!(texto(&l[0]), "abvermelho fim ");
        assert!(l[0].iter().any(|t| t.texto == "vermelho" && t.estilo.contains(PALETA[1])));
        let cur = l[0].iter().find(|t| t.cursor).unwrap();
        assert_eq!(cur.texto, " ", "cursor depois do texto");
        assert!(l[1].is_empty());
    }

    #[test]
    fn cursor_some_quando_o_shell_esconde_e_rgb_passa_direto() {
        let mut p = nova_tela(20, 3);
        p.process(b"\x1b[?25l\x1b[38;2;1;2;3mx");
        let l = linhas(p.screen());
        assert!(!l.iter().flatten().any(|t| t.cursor));
        assert!(l[0][0].estilo.contains("#010203"));
        assert_eq!(cor(vt100::Color::Idx(16)).unwrap(), "#000000");
        assert_eq!(cor(vt100::Color::Idx(231)).unwrap(), "#ffffff");
        assert_eq!(cor(vt100::Color::Idx(232)).unwrap(), "#080808");
    }

    #[test]
    fn redimensionar_e_caber() {
        let mut p = nova_tela(80, 24);
        redimensionar(&mut p, 100, 30);
        assert_eq!(p.screen().size(), (nz(30), nz(100)));
        assert_eq!(cabe(0.0, 0.0), (20, 5));
        assert_eq!(cabe(20.0 + COLUNA_PX * 80.0, 16.0 + LINHA_PX * 24.0), (80, 24));
    }

    #[test]
    fn teclas_viram_bytes_de_terminal() {
        let n = Mods::default();
        let ctrl = Mods { ctrl: true, ..n };
        assert_eq!(tecla("a", n, false), Acao::Enviar(b"a".to_vec()));
        assert_eq!(tecla("ç", n, false), Acao::Enviar("ç".as_bytes().to_vec()));
        assert_eq!(tecla("c", ctrl, false), Acao::Enviar(vec![3]), "Ctrl+C interrompe");
        assert_eq!(tecla("C", Mods { shift: true, ..ctrl }, false), Acao::Copiar);
        assert_eq!(tecla("v", ctrl, false), Acao::Colar);
        assert_eq!(tecla("Insert", Mods { shift: true, ..n }, false), Acao::Colar);
        assert_eq!(tecla("@", Mods { ctrl: true, alt: true, shift: false }, false), Acao::Enviar(b"@".to_vec()), "AltGr digita o caractere");
        assert_eq!(tecla("b", Mods { alt: true, ..n }, false), Acao::Enviar(b"\x1bb".to_vec()));
        assert_eq!(tecla("Enter", n, false), Acao::Enviar(b"\r".to_vec()));
        assert_eq!(tecla("Backspace", n, false), Acao::Enviar(vec![0x7f]));
        assert_eq!(tecla("ArrowUp", n, false), Acao::Enviar(b"\x1b[A".to_vec()));
        assert_eq!(tecla("ArrowUp", n, true), Acao::Enviar(b"\x1bOA".to_vec()));
        assert_eq!(tecla("ArrowLeft", ctrl, true), Acao::Enviar(b"\x1b[1;5D".to_vec()), "Ctrl+seta pula palavra");
        assert_eq!(tecla("Delete", n, false), Acao::Enviar(b"\x1b[3~".to_vec()));
        assert_eq!(tecla("F5", n, false), Acao::Enviar(b"\x1b[15~".to_vec()));
        assert_eq!(tecla("Tab", Mods { shift: true, ..n }, false), Acao::Enviar(b"\x1b[Z".to_vec()));
        assert_eq!(tecla("Shift", n, false), Acao::Ignorar);
        assert_eq!(tecla("CapsLock", n, false), Acao::Ignorar);
    }

    #[test]
    fn previa_desenha_sem_quebrar() {
        let mut p = nova_tela(70, 20);
        p.process(PREVIA.as_bytes());
        let l = linhas(p.screen());
        assert!(l.iter().any(|t| texto(t).contains("PS C:\\Projetos\\Orion>")));
    }
}
