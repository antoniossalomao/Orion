//! Código de recuperação (F02.10): imprime a folha com o código, que só existe em memória, e apaga a página
//! temporária logo depois. Nada disto vai para log (REGRAS.md: segredos nunca em log).

const PREFIXO: &str = "orion-recuperacao-";
/// Páginas de impressão criadas nesta execução, para apagar assim que o formulário fecha.
static PAGINAS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Apaga as páginas de impressão desta execução (o navegador já carregou a página; o arquivo não
/// precisa ficar).
pub fn apagar_paginas() {
    if let Ok(mut g) = PAGINAS.lock() {
        for p in g.drain(..) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Na abertura do app: apaga páginas que sobraram de execuções que terminaram antes da limpeza
/// (o código impresso nunca fica em disco além disso).
pub fn limpar_restos() {
    let Ok(entradas) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in entradas.flatten() {
        let nome = e.file_name();
        let nome = nome.to_string_lossy();
        if nome.starts_with(PREFIXO) && nome.ends_with(".html") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Imprime o código: grava uma página mínima na pasta temporária (só o dono lê), abre no navegador
/// padrão, que já chama a janela de impressão, e apaga o arquivo em 60 segundos, quando o formulário
/// fecha ou na próxima abertura do app, o que vier primeiro.
pub fn print(code: &str, english: Option<bool>) -> Result<(), String> {
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Código inválido para impressão".into());
    }
    let path = std::env::temp_dir().join(format!("{PREFIXO}{}.html", std::process::id()));
    // textos pelo catálogo Fluent, no idioma pedido (o da interface, ou o escolhido no primeiro uso)
    let anterior = crate::i18n::english();
    if let Some(en) = english {
        crate::i18n::set_english(en);
    }
    let (en, titulo, instrucoes) = (
        crate::i18n::english(),
        crate::i18n::text("Código de recuperação do Orion"),
        crate::i18n::text("Guarde esta folha fora do computador. Ele abre seus dados se você esquecer a senha e só vale uma vez: depois de usado, o Orion gera outro."),
    );
    crate::i18n::set_english(anterior);
    let html = format!(
        "<!doctype html><html lang={}><meta charset=utf-8><title>{titulo}</title>\
         <style>body{{font:16px system-ui,sans-serif;margin:48px}}code{{font:24px ui-monospace,Consolas,monospace;letter-spacing:.06em}}</style>\
         <h1>{titulo}</h1>\
         <p>{instrucoes}</p>\
         <p><code>{code}</code></p>\
         <script>addEventListener('load',()=>setTimeout(()=>print(),300))</script></html>",
        if en { "en" } else { "pt-BR" }
    );
    {
        use std::io::Write;
        let mut opt = std::fs::OpenOptions::new();
        opt.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opt.mode(0o600);
        }
        let mut file = opt.open(&path).map_err(|_| "Não foi possível preparar a página de impressão".to_string())?;
        file.write_all(html.as_bytes()).map_err(|_| "Não foi possível preparar a página de impressão".to_string())?;
    }
    #[cfg(windows)]
    let aberto = {
        use std::os::windows::process::CommandExt;
        // `cmd /C start` sem CREATE_NO_WINDOW abre um terminal antes do navegador
        std::process::Command::new("cmd").creation_flags(0x0800_0000).args(["/C", "start", ""]).arg(&path).spawn()
    };
    #[cfg(not(windows))]
    let aberto = std::process::Command::new("xdg-open").arg(&path).spawn();
    if let Ok(mut g) = PAGINAS.lock() {
        g.push(path.clone());
    }
    let apagar = path.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let _ = std::fs::remove_file(apagar);
    });
    aberto.map(|_| ()).map_err(|_| {
        let _ = std::fs::remove_file(&path);
        "Não foi possível abrir o navegador para imprimir".to_string()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn codigo_com_caractere_estranho_nao_vira_pagina() {
        for ruim in ["", "ORION 7K2Q", "<script>", "ORION-7K2Q\n"] {
            assert!(super::print(ruim, Some(false)).is_err(), "{ruim:?}");
        }
    }
}
