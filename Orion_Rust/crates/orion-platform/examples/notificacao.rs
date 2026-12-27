//! Aceite manual da notificação com botões: `cargo run -p orion-platform --example notificacao`.
//! Mostra o pior caso que cabe (3 linhas) e escreve no terminal a ação clicada.
use orion_platform::toast;

fn main() -> Result<(), String> {
    toast::register(None)?;
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs_f64();
    let corpo = std::env::args().nth(1).unwrap_or_else(|| format!("nome: {}FIM", "a".repeat(103)));
    let (tx, rx) = std::sync::mpsc::channel();
    toast::show(
        &toast::Toast {
            tag: "exemplo",
            title: "Aprovar abrir_app?",
            body: &corpo,
            note: "abre um programa",
            buttons: &[("Aprovar", "aprovar"), ("Negar", "negar"), ("Ver no Orion", "abrir")],
            click: "abrir",
            expires_at: agora + 120.0,
        },
        move |acao| {
            let _ = tx.send(acao);
        },
    )?;
    println!("texto do Windows em {}%; clique na notificação em até 2 minutos", toast::text_scale());
    match rx.recv_timeout(std::time::Duration::from_secs(120)) {
        Ok(acao) => println!("clicou: {acao}"),
        Err(_) => println!("sem clique"),
    }
    Ok(())
}
