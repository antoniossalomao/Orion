//! Faixas de versão da RustSec (`patched`, `unaffected` e as das funções afetadas).
//!
//! As faixas são requisitos do semver (`>= 1.2.3`, `^0.9`, `0.6.0`), mas a pergunta aqui é outra da do
//! Cargo: "esta versão exata está dentro da faixa?". O `VersionReq::matches` do crate `semver` recusa
//! pré-lançamento fora do mesmo `M.m.p` (regra de resolução do Cargo), e isso faria `1.0.0-rc.1` contar
//! como "fora de `>= 0.9`", ou seja, vulnerável sem ser: falso positivo. Por isso cada comparador vira um
//! intervalo explícito e a comparação usa a ordem completa do semver, pré-lançamento incluído.

use semver::{Comparator, Op, Prerelease, Version, VersionReq};

/// Limite inferior (inclusivo) e superior (exclusivo) de um comparador; `None` é sem limite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interval {
    pub low: Option<Version>,
    pub high: Option<Version>,
}

fn v(major: u64, minor: u64, patch: u64, pre: &Prerelease) -> Version {
    Version { major, minor, patch, pre: pre.clone(), build: Default::default() }
}

/// Teto sintético: `M.m.p-0` fica abaixo de qualquer pré-lançamento de `M.m.p`, então `^1.2` não alcança
/// `2.0.0-alpha`.
fn top(major: u64, minor: u64, patch: u64) -> Version {
    v(major, minor, patch, &Prerelease::new("0").expect("pré-lançamento fixo"))
}

fn plain(major: u64, minor: u64, patch: u64) -> Version {
    v(major, minor, patch, &Prerelease::EMPTY)
}

/// O intervalo que um comparador descreve.
pub fn interval(c: &Comparator) -> Interval {
    let (ma, mi, pa) = (c.major, c.minor, c.patch);
    let exact = || v(ma, mi.unwrap_or(0), pa.unwrap_or(0), &c.pre);
    match c.op {
        Op::Exact | Op::Wildcard => match (mi, pa) {
            (Some(_), Some(_)) if c.op == Op::Exact => Interval { low: Some(exact()), high: Some(next_after(&exact())) },
            (Some(m), _) => Interval { low: Some(plain(ma, m, 0)), high: Some(top(ma, m + 1, 0)) },
            (None, _) => Interval { low: Some(plain(ma, 0, 0)), high: Some(top(ma + 1, 0, 0)) },
        },
        Op::Greater => match (mi, pa) {
            (Some(_), Some(_)) => Interval { low: Some(next_after(&exact())), high: None },
            (Some(m), None) => Interval { low: Some(plain(ma, m + 1, 0)), high: None },
            (None, _) => Interval { low: Some(plain(ma + 1, 0, 0)), high: None },
        },
        Op::GreaterEq => Interval { low: Some(exact()), high: None },
        Op::Less => Interval { low: None, high: Some(exact()) },
        Op::LessEq => match (mi, pa) {
            (Some(_), Some(_)) => Interval { low: None, high: Some(next_after(&exact())) },
            (Some(m), None) => Interval { low: None, high: Some(top(ma, m + 1, 0)) },
            (None, _) => Interval { low: None, high: Some(top(ma + 1, 0, 0)) },
        },
        Op::Tilde => match mi {
            Some(m) => Interval { low: Some(exact()), high: Some(top(ma, m + 1, 0)) },
            None => Interval { low: Some(exact()), high: Some(top(ma + 1, 0, 0)) },
        },
        Op::Caret => {
            let high = match (ma, mi, pa) {
                (0, Some(0), Some(p)) => top(0, 0, p + 1),
                (0, Some(m), _) if m > 0 => top(0, m + 1, 0),
                (0, Some(0), None) => top(0, 1, 0),
                (0, None, _) => top(1, 0, 0),
                _ => top(ma + 1, 0, 0),
            };
            Interval { low: Some(exact()), high: Some(high) }
        }
        // Op é `non_exhaustive`: operador novo não conhecido conta como "qualquer versão", o lado seguro
        // para `patched` não vale (não marca nada como corrigido sem saber).
        _ => Interval { low: None, high: None },
    }
}

/// A menor versão maior que `x`: `x` com o build de pré-lançamento "0" no patch seguinte não serve para
/// pré-lançamentos, então usa-se `x` + metadado mínimo de ordem. Na prática basta para limite exclusivo:
/// para `x` sem pré-lançamento, `M.m.(p+1)-0`; com pré-lançamento, `x` acrescido de `.0` (ordem semver).
fn next_after(x: &Version) -> Version {
    if x.pre.is_empty() {
        top(x.major, x.minor, x.patch + 1)
    } else {
        let pre = Prerelease::new(&format!("{}.0", x.pre.as_str())).unwrap_or_else(|_| x.pre.clone());
        v(x.major, x.minor, x.patch, &pre)
    }
}

impl Interval {
    pub fn contains(&self, x: &Version) -> bool {
        let cmp = |a: &Version, b: &Version| a.cmp_precedence(b);
        self.low.as_ref().is_none_or(|l| cmp(x, l).is_ge()) && self.high.as_ref().is_none_or(|h| cmp(x, h).is_lt())
    }
}

/// `x` satisfaz todos os comparadores do requisito (vírgula é "e").
pub fn matches(req: &VersionReq, x: &Version) -> bool {
    req.comparators.iter().all(|c| interval(c).contains(x))
}

/// `x` cai em alguma das faixas (lista é "ou").
pub fn any_matches(reqs: &[VersionReq], x: &Version) -> bool {
    reqs.iter().any(|r| matches(r, x))
}

/// Menor versão que satisfaz o requisito, quando ele tem limite inferior (`>= 1.2.3, < 2` → 1.2.3).
pub fn minimum(req: &VersionReq) -> Option<Version> {
    let mut low: Option<Version> = None;
    for c in &req.comparators {
        if let Some(l) = interval(c).low {
            if low.as_ref().is_none_or(|x| l.cmp_precedence(x).is_gt()) {
                low = Some(l);
            }
        }
    }
    let low = low?;
    // menor versão "publicável": sem o pré-lançamento sintético que os tetos usam
    let low = if low.pre.as_str() == "0" { plain(low.major, low.minor, low.patch) } else { low };
    matches(req, &low).then_some(low)
}

/// Faixa de compatibilidade do Cargo: `1.4.2` e `1.9.0` são a mesma (`1`); `0.4.2` e `0.4.9` também
/// (`0.4`); `0.0.3` só ela mesma. Atualizar dentro da faixa não exige mexer em `Cargo.toml`.
pub fn compat(x: &Version) -> (u64, u64, u64) {
    if x.major > 0 {
        (x.major, 0, 0)
    } else if x.minor > 0 {
        (0, x.minor, 0)
    } else {
        (0, 0, x.patch)
    }
}

/// Lê uma lista de faixas da base; a que não parse vira erro com o texto original.
pub fn parse_all(raw: &[String]) -> Result<Vec<VersionReq>, String> {
    raw.iter().map(|r| VersionReq::parse(r.trim()).map_err(|e| format!("faixa {r:?}: {e}"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(s: &str) -> VersionReq {
        VersionReq::parse(s).unwrap()
    }
    fn ver(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn faixas_basicas() {
        assert!(matches(&r(">= 1.2.3"), &ver("1.2.3")));
        assert!(!matches(&r(">= 1.2.3"), &ver("1.2.2")));
        assert!(matches(&r(">= 1.2.3, < 1.3.0"), &ver("1.2.9")));
        assert!(!matches(&r(">= 1.2.3, < 1.3.0"), &ver("1.3.0")));
        assert!(matches(&r("< 0.8"), &ver("0.7.9")));
        assert!(!matches(&r("< 0.8"), &ver("0.8.0")));
        assert!(matches(&r("<= 0.1.2"), &ver("0.1.2")));
        assert!(!matches(&r("<= 0.1.2"), &ver("0.1.3")));
        assert!(matches(&r("> 1.0"), &ver("1.1.0")));
        assert!(!matches(&r("> 1.0"), &ver("1.0.9")));
    }

    #[test]
    fn caret_e_tilde() {
        // versão solta é caret, como no Cargo e no cargo-audit
        assert!(matches(&r("0.6.0"), &ver("0.6.4")));
        assert!(!matches(&r("0.6.0"), &ver("0.7.0")));
        assert!(matches(&r("^1.2"), &ver("1.9.9")));
        assert!(!matches(&r("^1.2"), &ver("2.0.0-alpha")));
        assert!(matches(&r("^0.0.3"), &ver("0.0.3")));
        assert!(!matches(&r("^0.0.3"), &ver("0.0.4")));
        assert!(matches(&r("~1.2.3"), &ver("1.2.9")));
        assert!(!matches(&r("~1.2.3"), &ver("1.3.0")));
        assert!(matches(&r("=1.2.3"), &ver("1.2.3")));
        assert!(!matches(&r("=1.2.3"), &ver("1.2.4")));
        assert!(matches(&r("1.*"), &ver("1.4.0")));
    }

    #[test]
    fn pre_lancamento_nao_vira_falso_positivo() {
        // o `matches` do semver diria false aqui; para segurança, 1.0.0-rc.1 é maior que 0.9
        assert!(!r(">= 0.9").matches(&ver("1.0.0-rc.1")));
        assert!(matches(&r(">= 0.9"), &ver("1.0.0-rc.1")));
        // beta antes da correção continua vulnerável
        assert!(!matches(&r(">= 1.2.0"), &ver("1.2.0-beta.1")));
        assert!(matches(&r(">= 0.3.0-beta.1"), &ver("0.3.0-beta.2")));
        assert!(matches(&r(">= 0.3.0-beta.1"), &ver("0.3.0")));
    }

    #[test]
    fn minimo_e_faixa() {
        assert_eq!(minimum(&r(">= 1.2.3, < 1.3.0")), Some(ver("1.2.3")));
        assert_eq!(minimum(&r("^0.9.5")), Some(ver("0.9.5")));
        assert_eq!(minimum(&r("> 1.0.4")), Some(ver("1.0.5")));
        assert_eq!(minimum(&r("< 2")), None);
        assert_eq!(compat(&ver("1.4.2")), compat(&ver("1.9.0")));
        assert_ne!(compat(&ver("0.4.2")), compat(&ver("0.5.0")));
        assert_ne!(compat(&ver("0.0.3")), compat(&ver("0.0.4")));
    }
}
