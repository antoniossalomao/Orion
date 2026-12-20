//! Organizador de Downloads com pastas extras (F25.02): a Área de Trabalho entra pelas mesmas regras
//! e o desfazer de 7 dias devolve tudo ao lugar.
use orion_core::downloads::Downloads;
use orion_policy::PathGuard;
use orion_store::Store;
use orion_testkit::Relogio;
use std::sync::Arc;

fn velho(p: &std::path::Path) {
    let f = std::fs::File::options().write(true).open(p).unwrap();
    f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(120)).unwrap();
}

#[test]
fn organiza_downloads_e_desktop_e_desfaz_7_dias() {
    let d = tempfile::tempdir().unwrap();
    let raiz = d.path().canonicalize().unwrap();
    let (dl, desk, dest) = (raiz.join("dl"), raiz.join("desk"), raiz.join("docs"));
    for p in [&dl, &desk, &dest] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(dl.join("a.pdf"), "1").unwrap();
    std::fs::write(desk.join("b.pdf"), "2").unwrap();
    std::fs::write(desk.join("fica.txt"), "3").unwrap();
    for f in [dl.join("a.pdf"), desk.join("b.pdf"), desk.join("fica.txt")] {
        velho(&f);
    }
    let regras = raiz.join("regras.yaml");
    std::fs::write(&regras, format!("pasta: {}\npastas: [{}]\nregras:\n  - {{extensoes: [pdf], destino: {}}}\n", dl.display(), desk.display(), dest.display())).unwrap();

    let rel = Relogio::em(1_796_904_000.0);
    let mem = Arc::new(Store::open_with(raiz.join("o.db"), None, rel.clock()).unwrap());
    let mut guard = PathGuard::new(vec![]);
    guard.safe_roots = vec![raiz.clone()];
    let o = Downloads::new(regras, mem, guard);
    o.conceder().unwrap();
    let r = o.rodar(false);
    assert_eq!(r.status, "ok");
    assert_eq!(r.movidos.len(), 2, "{:?}", r.recusados);
    assert!(dest.join("a.pdf").is_file() && dest.join("b.pdf").is_file() && desk.join("fica.txt").is_file());

    assert!(o.desfazer("semana").is_err());
    let v = o.desfazer("7dias").unwrap();
    assert_eq!(v["desfeitos"].as_array().unwrap().len(), 2);
    assert!(dl.join("a.pdf").is_file() && desk.join("b.pdf").is_file());
}

fn montar(raiz: &std::path::Path, yaml: &str) -> Downloads {
    let regras = raiz.join("regras.yaml");
    std::fs::write(&regras, yaml).unwrap();
    let rel = Relogio::em(1_796_904_000.0);
    let mem = Arc::new(Store::open_with(raiz.join("o.db"), None, rel.clock()).unwrap());
    let mut guard = PathGuard::new(vec![]);
    guard.safe_roots = vec![raiz.to_path_buf()];
    Downloads::new(regras, mem, guard)
}

/// F12.05: a regra sua vem antes; o resto com tipo conhecido vai para a subpasta do tipo; o que não
/// tem tipo, o que ainda baixa e o que é recente ficam onde estão. Nada é apagado.
#[test]
fn categoriza_por_tipo_depois_das_regras() {
    let d = tempfile::tempdir().unwrap();
    let raiz = d.path().canonicalize().unwrap();
    let (dl, faturas) = (raiz.join("dl"), raiz.join("faturas"));
    std::fs::create_dir_all(&dl).unwrap();
    for n in ["fatura-dez.pdf", "relatorio.PDF", "foto.jpg", "setup.exe", "app.msix", "musica.mp3", "dados.tar.gz", "sem_extensao", "estranho.xyz", "baixando.zip.crdownload"] {
        std::fs::write(dl.join(n), "x").unwrap();
        velho(&dl.join(n));
    }
    std::fs::write(dl.join("novo.png"), "x").unwrap(); // recente: fica para a próxima passada
    let o = montar(&raiz, &format!("pasta: {}\npor_tipo: {}\nregras:\n  - {{tipo: documentos, padrao: \"fatura*\", destino: {}}}\n", dl.display(), dl.display(), faturas.display()));
    o.conceder().unwrap();

    let prev = o.rodar(true);
    assert_eq!(prev.movidos.len(), 6, "{:?}", prev.recusados);
    assert!(dl.join("foto.jpg").is_file(), "simular não mexe");

    let r = o.rodar(false);
    assert_eq!(r.status, "ok");
    assert_eq!(r.movidos.len(), 6, "{:?}", r.recusados);
    assert!(faturas.join("fatura-dez.pdf").is_file());
    assert!(dl.join("Documentos/relatorio.PDF").is_file());
    assert!(dl.join("Imagens/foto.jpg").is_file());
    assert!(dl.join("Instaladores/app.msix").is_file());
    assert!(dl.join("Áudio/musica.mp3").is_file());
    assert!(dl.join("Compactados/dados.tar.gz").is_file());
    for fica in ["setup.exe", "sem_extensao", "estranho.xyz", "baixando.zip.crdownload", "novo.png"] {
        assert!(dl.join(fica).is_file(), "{fica} devia ficar");
    }
    let por: Vec<&str> = r.movidos.iter().map(|m| m["por"].as_str().unwrap()).collect();
    assert!(por.contains(&"regra 1") && por.contains(&"tipo imagens"), "{por:?}");

    // a segunda passada não entra nas subpastas nem move de novo
    assert_eq!(o.rodar(false).movidos.len(), 0);
    let v = o.desfazer("hoje").unwrap();
    assert_eq!(v["desfeitos"].as_array().unwrap().len(), 6);
    assert!(dl.join("foto.jpg").is_file() && dl.join("fatura-dez.pdf").is_file());
}

/// Nenhuma extensão da tabela de tipos é das que a política recusa: o que tem tipo pode ser movido,
/// e executável fica onde está sem virar recusa a cada passada.
#[test]
fn tipos_so_tem_extensao_que_a_politica_aceita() {
    let d = tempfile::tempdir().unwrap();
    let raiz = d.path().canonicalize().unwrap();
    let mut guard = PathGuard::new(vec![]);
    guard.safe_roots = vec![raiz.clone()];
    for (_, _, exts) in orion_core::downloads::CATEGORIAS {
        for e in exts {
            assert_eq!(guard.check_write(&raiz.join(format!("x.{e}")).to_string_lossy()), None, "{e}");
        }
    }
}

/// Sem `por_tipo`, nada muda para quem já tinha regras: o que nenhuma regra pega fica.
#[test]
fn sem_por_tipo_o_resto_fica() {
    let d = tempfile::tempdir().unwrap();
    let raiz = d.path().canonicalize().unwrap();
    let (dl, img) = (raiz.join("dl"), raiz.join("img"));
    std::fs::create_dir_all(&dl).unwrap();
    for n in ["a.png", "b.pdf"] {
        std::fs::write(dl.join(n), "x").unwrap();
        velho(&dl.join(n));
    }
    let o = montar(&raiz, &format!("pasta: {}\nregras:\n  - {{tipo: imagens, destino: {}}}\n", dl.display(), img.display()));
    o.conceder().unwrap();
    let r = o.rodar(false);
    assert_eq!(r.movidos.len(), 1);
    assert!(img.join("a.png").is_file() && dl.join("b.pdf").is_file());
}

/// Tipo desconhecido e arquivo sem regra nem `por_tipo` não passam; `por_tipo` sozinho vale.
#[test]
fn valida_tipo_e_arquivo_so_com_por_tipo() {
    let d = tempfile::tempdir().unwrap();
    let raiz = d.path().canonicalize().unwrap();
    let o = montar(&raiz, "regras:\n  - {tipo: musicas, destino: ~/x}\n");
    assert!(o.carregar().2.contains("desconhecido"));
    assert!(o.conceder().is_err());
    let o = montar(&raiz, "pasta: ~/Downloads\n");
    assert!(!o.carregar().2.is_empty());
    let o = montar(&raiz, &format!("por_tipo: {}\n", raiz.display()));
    assert!(o.carregar().0.is_some(), "{}", o.carregar().2);
}
