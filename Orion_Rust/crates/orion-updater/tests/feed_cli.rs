//! O feed assinado pelo workflow de release (`.github/workflows/release.yml`) tem de passar no
//! atualizador. Os arquivos em `fixtures/` saíram do mesmo `jq` do workflow e da CLI `minisign -S`
//! (assinatura com pré-hash, o padrão da CLI) com uma chave descartável só de teste, que não assina
//! nenhum release de verdade.

use orion_updater::{verify_feed, UpdateError};

const FEED: &[u8] = include_bytes!("fixtures/latest.json");
const SIG: &str = include_str!("fixtures/latest.json.minisig");
const PUB: &str = include_str!("fixtures/minisign-teste.pub");
const PUB_DO_RELEASE: &str = include_str!("../../orion-setup/release/minisign.pub");

#[test]
fn feed_do_workflow_assinado_pela_cli_e_aceito() {
    let feed = verify_feed(FEED, SIG, PUB).unwrap();
    assert_eq!(feed.version, "0.1.0");
    assert_eq!(feed.channel, "stable");
    let nomes: Vec<&str> = feed.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(nomes, ["orion.exe", "orion-llama.exe"]);
    assert!(feed.files.iter().all(|f| f.url.starts_with("https://github.com/") && f.url.ends_with(&f.name)));
}

#[test]
fn feed_alterado_depois_de_assinado_e_recusado() {
    let mut adulterado = FEED.to_vec();
    let pos = adulterado.windows(5).position(|w| w == b"0.1.0").unwrap();
    adulterado[pos + 4] = b'9';
    assert!(matches!(verify_feed(&adulterado, SIG, PUB), Err(UpdateError::BadSignature(_))));
}

#[test]
fn chave_do_release_nao_aceita_assinatura_de_outra_chave() {
    assert!(PUB_DO_RELEASE.lines().any(|l| l.starts_with("RW")), "minisign.pub do instalador não pode estar vazio");
    assert!(matches!(verify_feed(FEED, SIG, PUB_DO_RELEASE), Err(UpdateError::BadSignature(_))));
}
