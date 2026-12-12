//! `calcular` (F25.07): conta exata sem o modelo fazer aritmética de cabeça. Só números, `+ - * / % ^`,
//! parênteses e as funções `raiz`/`sqrt`, `abs`, `arred`/`round`, `piso`/`floor`, `teto`/`ceil`, `ln`,
//! `log` (base 10), `sen`/`sin`, `cos`, `tan`, e as constantes `pi` e `e`. Aceita vírgula decimal.
//! Não executa nada: a expressão é lida por um analisador próprio, nunca por shell ou `eval`
//! (REGRAS.md: o que o modelo escreve nunca vira comando para o computador).
use super::registry::{obj, Tool};
use serde_json::json;

/// Tamanho máximo da expressão.
pub const MAX_EXPRESSAO: usize = 300;
const MAX_PROFUNDIDADE: usize = 40;

struct Leitor<'a> {
    s: &'a [u8],
    i: usize,
    prof: usize,
}

type R = Result<f64, String>;

impl Leitor<'_> {
    fn pula(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn olha(&mut self) -> Option<u8> {
        self.pula();
        self.s.get(self.i).copied()
    }
    fn soma(&mut self) -> R {
        let mut v = self.produto()?;
        while let Some(c @ (b'+' | b'-')) = self.olha() {
            self.i += 1;
            let d = self.produto()?;
            v = if c == b'+' { v + d } else { v - d };
        }
        Ok(v)
    }
    fn produto(&mut self) -> R {
        let mut v = self.unario()?;
        while let Some(c @ (b'*' | b'/' | b'%' | b'x')) = self.olha() {
            self.i += 1;
            let d = self.unario()?;
            v = match c {
                b'/' if d == 0.0 => return Err("divisão por zero".into()),
                b'/' => v / d,
                b'%' if d == 0.0 => return Err("resto por zero".into()),
                b'%' => v % d,
                _ => v * d,
            };
        }
        Ok(v)
    }
    fn unario(&mut self) -> R {
        match self.olha() {
            Some(b'-') => {
                self.i += 1;
                Ok(-self.unario()?)
            }
            Some(b'+') => {
                self.i += 1;
                self.unario()
            }
            _ => self.potencia(),
        }
    }
    fn potencia(&mut self) -> R {
        let base = self.atomo()?;
        if self.olha() == Some(b'^') {
            self.i += 1;
            let exp = self.unario()?;
            return Ok(base.powf(exp));
        }
        Ok(base)
    }
    fn atomo(&mut self) -> R {
        self.prof += 1;
        if self.prof > MAX_PROFUNDIDADE {
            return Err("expressão aninhada demais".into());
        }
        let r = self.atomo_interno();
        self.prof -= 1;
        r
    }
    fn atomo_interno(&mut self) -> R {
        match self.olha() {
            Some(b'(') => {
                self.i += 1;
                let v = self.soma()?;
                if self.olha() != Some(b')') {
                    return Err("falta fechar o parêntese".into());
                }
                self.i += 1;
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' || c == b',' => {
                let ini = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || matches!(self.s[self.i], b'.' | b',')) {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.s[ini..self.i]).unwrap_or("").replace(',', ".");
                t.parse::<f64>().map_err(|_| format!("número inválido: {t}"))
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let ini = self.i;
                while self.i < self.s.len() && self.s[self.i].is_ascii_alphabetic() {
                    self.i += 1;
                }
                let nome = std::str::from_utf8(&self.s[ini..self.i]).unwrap_or("").to_lowercase();
                match nome.as_str() {
                    "pi" => return Ok(std::f64::consts::PI),
                    "e" => return Ok(std::f64::consts::E),
                    _ => {}
                }
                let f: fn(f64) -> f64 = match nome.as_str() {
                    "raiz" | "sqrt" => f64::sqrt,
                    "abs" => f64::abs,
                    "arred" | "round" => f64::round,
                    "piso" | "floor" => f64::floor,
                    "teto" | "ceil" => f64::ceil,
                    "ln" => f64::ln,
                    "log" => f64::log10,
                    "sen" | "sin" => f64::sin,
                    "cos" => f64::cos,
                    "tan" => f64::tan,
                    _ => return Err(format!("função desconhecida: {nome}")),
                };
                if self.olha() != Some(b'(') {
                    return Err(format!("use {nome}(…)"));
                }
                Ok(f(self.atomo()?))
            }
            Some(c) => Err(format!("caractere inesperado: {}", c as char)),
            None => Err("expressão incompleta".into()),
        }
    }
}

/// Avalia a expressão.
pub fn calcular(expr: &str) -> R {
    if expr.chars().count() > MAX_EXPRESSAO {
        return Err(format!("expressão passa de {MAX_EXPRESSAO} caracteres"));
    }
    // aceita o sinal × e ÷ do teclado e o separador de milhar "1.000,50" vira 1000.50
    let e = expr.replace('×', "*").replace('÷', "/");
    let e = if e.contains(',') && e.contains('.') { e.replace('.', "") } else { e };
    if !e.is_ascii() {
        return Err("use só números, operadores e as funções da lista".into());
    }
    let mut l = Leitor { s: e.as_bytes(), i: 0, prof: 0 };
    let v = l.soma()?;
    if l.olha().is_some() {
        return Err(format!("sobrou texto a partir de '{}'", &e[l.i..]));
    }
    if !v.is_finite() {
        return Err("o resultado não é um número finito".into());
    }
    Ok(v)
}

fn formatar(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.10}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn tool() -> Tool {
    Tool::sync(
        "calcular",
        "Faz uma conta exata (use em vez de calcular de cabeça): + - * / % ^, parênteses, raiz(), abs(), arred(), ln(), log(), sen(), cos(), tan(), pi, e. Aceita vírgula decimal.",
        obj(json!({"expressao": {"type": "string"}}), &["expressao"]),
        |a| {
            let e = a.s("expressao")?;
            Ok(match calcular(&e) {
                Ok(v) => json!({"expressao": e, "resultado": formatar(v)}),
                Err(m) => json!({"erro": m}),
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contas_basicas_e_precedencia() {
        assert_eq!(calcular("2 + 3 * 4").unwrap(), 14.0);
        assert_eq!(calcular("(2 + 3) * 4").unwrap(), 20.0);
        assert_eq!(calcular("-2^2").unwrap(), -4.0);
        assert_eq!(calcular("2^3^2").unwrap(), 512.0);
        assert_eq!(calcular("10 % 4").unwrap(), 2.0);
        assert_eq!(calcular("1.000,50 * 2").unwrap(), 2001.0);
        assert_eq!(calcular("3,5 × 2").unwrap(), 7.0);
        assert_eq!(calcular("raiz(16) + abs(-1)").unwrap(), 5.0);
        assert!((calcular("sen(pi/2)").unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(formatar(0.1 + 0.2), "0.3");
        assert_eq!(formatar(1e3), "1000");
    }

    #[test]
    fn recusa_o_que_nao_e_conta() {
        assert!(calcular("1/0").is_err());
        assert!(calcular("rm -rf /").is_err());
        assert!(calcular("2 +").is_err());
        assert!(calcular("(1").is_err());
        assert!(calcular("x(1)").is_err());
        assert!(calcular(&"(".repeat(100)).is_err());
        assert!(calcular(&"1+".repeat(200)).is_err());
    }
}
