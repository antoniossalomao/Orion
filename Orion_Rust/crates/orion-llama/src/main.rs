//! Worker privado, distribuído pelo orion-setup; nunca abre porta ou herda credenciais.
//! Processo separado também evita misturar as duas versões do GGML (llama.cpp e Whisper).
//! `--resident` é o modo do Orion atual (um pedido por linha, modelo carregado entre eles); `--worker`
//! continua aceito para um app antigo durante a troca de versão (um pedido e fim da entrada).
#[cfg(windows)]
mod inference;

fn main() {
    #[cfg(windows)]
    if matches!(std::env::args().nth(1).as_deref(), Some("--resident" | "--worker")) {
        if inference::worker().is_ok() {
            return;
        }
    }
    std::process::exit(1);
}
