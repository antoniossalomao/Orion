//! F02.24: nada com segredo ou dado pessoal entra no vault, venha de onde vier (captura rápida, ler depois,
//! ferramentas de arquivo do agente). O detector é o mesmo do commit do vault (`orion_vault::SecretScanner`);
//! aqui ele roda antes de o arquivo existir, para o segredo nem chegar ao disco do vault.
//! (REGRAS.md: segredos nunca em log, audit ou processo filho.)

use std::path::{Component, Path, PathBuf};

/// `Err` com a frase para o Antônio quando o texto tem chave, token, senha ou dado pessoal. A frase diz só o
/// tipo do que foi achado, nunca o trecho.
pub fn checar(texto: &str) -> Result<(), String> {
    match orion_vault::SecretScanner::scan(texto) {
        Ok(()) => Ok(()),
        Err(orion_vault::ScanError::SecretFound(tipo)) => {
            Err(format!("o texto parece conter um dado sensível ({tipo}); nada foi gravado no vault. Tire esse trecho e tente de novo."))
        }
    }
}

/// O caminho resolvido de `alvo` fica dentro de `vault`? Vale também para arquivo e pastas que ainda não
/// existem: resolve o ancestral mais próximo que existe (links incluídos) e aplica o resto do caminho por
/// cima, com `..` voltando de verdade. Sem vault resolvível, `false`.
pub fn dentro_do_vault(vault: &Path, alvo: &Path) -> bool {
    let Ok(raiz) = std::fs::canonicalize(vault) else { return false };
    let alvo = if alvo.is_absolute() {
        alvo.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(d) => d.join(alvo),
            Err(_) => return false,
        }
    };
    let partes: Vec<Component> = alvo.components().collect();
    // o maior começo do caminho que o sistema resolve; o que vem depois ainda não existe
    let Some((base, k)) = (1..=partes.len()).rev().find_map(|k| std::fs::canonicalize(partes[..k].iter().collect::<PathBuf>()).ok().map(|b| (b, k))) else {
        return false;
    };
    let mut final_ = base;
    for c in &partes[k..] {
        match c {
            Component::ParentDir => {
                final_.pop();
            }
            Component::Normal(n) => final_.push(n),
            _ => {}
        }
    }
    final_.starts_with(&raiz)
}

/// Junta as duas checagens para as ferramentas que gravam arquivo: `Err` só quando o destino é o vault e o
/// texto tem segredo.
pub fn checar_destino(vault: Option<&Path>, alvo: &Path, texto: &str) -> Result<(), String> {
    match vault {
        Some(v) if dentro_do_vault(v, alvo) => checar(texto),
        _ => Ok(()),
    }
}
