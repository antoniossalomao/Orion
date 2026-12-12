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
