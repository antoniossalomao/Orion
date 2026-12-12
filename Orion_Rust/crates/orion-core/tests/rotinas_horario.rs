//! Gatilho `horario` das rotinas (F12.11): valida HH:MM e só a concedida daquele minuto é devida.
use orion_core::rotinas::RotinaStore;
use orion_store::Store;
use orion_testkit::Relogio;
use std::sync::Arc;

fn store(d: &std::path::Path) -> RotinaStore {
    let rel = Relogio::em(1_796_904_000.0);
    let mem = Arc::new(Store::open_with(d.join("r.db"), None, rel.clock()).unwrap());
    RotinaStore::new(d.join("rotinas"), mem)
}

#[test]
fn horario_valida_e_so_a_concedida_do_minuto_e_devida() {
    let d = tempfile::tempdir().unwrap();
    let r = store(d.path());
    std::fs::create_dir_all(&r.pasta).unwrap();
    std::fs::write(r.pasta.join("manha.yaml"), "descricao: Manhã\ngatilhos:\n  - {tipo: horario, valor: \"08:45\"}\npassos:\n  - briefing: true\n").unwrap();
    std::fs::write(r.pasta.join("ruim.yaml"), "gatilhos:\n  - {tipo: horario, valor: \"25:00\"}\npassos:\n  - briefing: true\n").unwrap();

    assert!(r.obter("ruim").unwrap().erro.unwrap().contains("HH:MM"));
    assert!(r.devidas("08:45").is_empty(), "sem concessão não roda");
    r.conceder("manha").unwrap();
    assert_eq!(r.devidas("08:45"), ["manha"]);
    assert!(r.devidas("08:46").is_empty());
}
