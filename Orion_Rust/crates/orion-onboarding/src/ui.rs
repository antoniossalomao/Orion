//! Telas do primeiro uso em Dioxus, no desenho do instalador: céu à esquerda, etapa à direita, barra de
//! etapas discreta, linhas simples, botão vazado com seta e entrada escalonada dos elementos.
//! O estado e a validação ficam em [`crate::form`]; o que precisa do núcleo vai por [`crate::ipc::Link`].
use crate::form::{Field, FolderList, Form, PROVIDERS, STEPS};
use crate::ipc::Link;
use dioxus::desktop::use_window;
use dioxus::prelude::*;
use orion_ui::{center, round_corners, SkyPane, Steps, TitleBar};
use serde_json::{json, Value};
use zeroize::Zeroize;

const CSS: &str = include_str!("../assets/onboarding.css");
const OK_TEXT: &str = "Conexão verificada";
const STARS: [&str; STEPS + 1] = ["Betelgeuse", "Bellatrix", "Alnitak", "Alnilam", "Mintaka", "Saiph", "Rigel"];

/// Opções de abertura.
#[derive(Clone)]
pub struct Launch {
    /// Valores padrão vindos do núcleo (usuário, pastas sugeridas, itens detectados…).
    pub defaults: Value,
    pub link: Link,
    /// Etapa inicial (`--step=N`, de 0 a 6), usada para capturas de tela.
    pub start_step: usize,
    /// Sem processo principal: não lê nem grava rascunho e responde com dados de exemplo.
    pub preview: bool,
    pub english: bool,
}

/// Abre a janela do primeiro uso e só volta quando ela fecha.
pub fn run(launch: Launch) {
    let dir = orion_ui::webview_data_dir();
    let cfg = orion_ui::window_config("Orion", dir, CSS);
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).with_context(launch).launch(App);
}

fn tr<'a>(en: bool, pt: &'a str, english: &'a str) -> &'a str {
    if en {
        english
    } else {
        pt
    }
}

fn idle(f: &Form) -> bool {
    !f.busy && f.testing.is_none()
}

// ---------- ações ----------

fn go_next(mut st: Signal<Form>) {
    let mut f = st.write();
    if !idle(&f) {
        return;
    }
    match f.validate_step(f.step) {
        Ok(()) if f.step + 1 < STEPS => {
            f.error.clear();
            f.step += 1;
            f.save_draft();
        }
        Ok(()) => {}
        Err(e) => f.error = e,
    }
}

fn go_back(mut st: Signal<Form>) {
    let mut f = st.write();
    if idle(&f) && f.step > 0 {
        f.error.clear();
        f.step -= 1;
        f.save_draft();
    }
}

fn save(mut st: Signal<Form>, link: Link) {
    let body = {
        let mut f = st.write();
        if !idle(&f) || f.step + 1 != STEPS {
            return;
        }
        f.error.clear();
        if let Err(e) = f.validate() {
            f.error = e;
            return;
        }
        f.busy = true;
        f.take_request()
    };
    spawn(async move {
        let r = link.call("configurar", body).await;
        let mut f = st.write();
        f.busy = false;
        match r {
            Ok(done) => {
                Form::clear_draft();
                f.password.zeroize();
                f.confirmation.zeroize();
                f.code = done["recovery_code"].as_str().map(str::to_string);
                f.warnings = done["warnings"].as_array().map_or(0, Vec::len);
                f.step = STEPS;
            }
            Err(e) => f.error = e,
        }
    });
}

fn finish(st: Signal<Form>, link: &Link, window: &dioxus::desktop::DesktopContext) {
    let f = st.read();
    if f.autostart != f.autostart0 {
        link.notify("autostart", json!(f.autostart));
    }
    link.notify("pronto", Value::Null);
    window.close();
}

/// Testa uma chave (ou o bot do Telegram) só no provedor escolhido.
fn test_key(mut st: Signal<Form>, link: Link, provider: &'static str, key: &'static str) {
    let value = {
        let mut f = st.write();
        if !idle(&f) {
            return;
        }
        f.testing = Some(key);
        f.tests.remove(key);
        f.get(Field::Secret(key)).to_string()
    };
    spawn(async move {
        let r = link.call("testar", json!({"provider":provider,"key":value})).await;
        let mut f = st.write();
        f.testing = None;
        f.tests.insert(key.into(), r.map(|_| OK_TEXT.to_string()).unwrap_or_else(|e| e));
    });
}

fn preview_import(mut st: Signal<Form>, link: Link) {
    let body = {
        let mut f = st.write();
        if !idle(&f) {
            return;
        }
        f.testing = Some("import");
        json!({"provider":"import","path":f.import_path,"kind":f.import_kind})
    };
    spawn(async move {
        let r = link.call("testar", body).await;
        let mut f = st.write();
        f.testing = None;
        match r {
            Ok(v) => {
                if !f.imports.iter().any(|i| i["digest"] == v["digest"] && i["kind"] == f.import_kind) {
                    let item = json!({"path":f.import_path,"kind":f.import_kind,"source":f.import_source,"project":f.import_project,"digest":v["digest"],"count":v["count"],"description":v["description"]});
                    f.imports.push(item);
                }
                // a última etapa não passa por Avançar: a importação escolhida entra no rascunho aqui
                f.save_draft();
                f.tests.insert("import".into(), OK_TEXT.into());
            }
            Err(e) => {
                f.tests.insert("import".into(), e);
            }
        }
    });
}

fn connect_drive(mut st: Signal<Form>, link: Link, mut token: Signal<u64>) {
    let (body, mine) = {
        let mut f = st.write();
        if !idle(&f) {
            return;
        }
        f.testing = Some("drive");
        f.tests.remove("drive");
        token += 1;
        (json!({"provider":"drive","client_id":f.drive_client,"client_secret":f.drive_secret}), *token.peek())
    };
    spawn(async move {
        let r = link.call("testar", body).await;
        if *token.peek() != mine {
            return; // cancelado enquanto esperava o Google
        }
        let mut f = st.write();
        f.testing = None;
        f.drive_connected = r.is_ok();
        if f.drive_connected {
            f.drive_secret.zeroize();
        }
        f.tests.insert("drive".into(), r.map(|_| OK_TEXT.to_string()).unwrap_or_else(|e| e));
    });
}

fn cancel_drive(mut st: Signal<Form>, mut token: Signal<u64>) {
    token += 1;
    let mut f = st.write();
    f.testing = None;
    f.tests.remove("drive");
}

/// O que cada botão Escolher abre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Folder,
    File,
    Save,
}

/// Tipo de seletor, título e filtro para o campo `key` (`"skills"` na importação vira pasta).
fn pick_for(key: &str, en: bool) -> (Pick, &'static str, Option<(&'static str, &'static [&'static str])>) {
    match key {
        "recovery" => (Pick::Save, tr(en, "Salvar recuperação do Orion", "Save Orion recovery"), Some((tr(en, "Arquivo de texto", "Text file"), &["txt"]))),
        "import_path" => (Pick::File, tr(en, "Escolha o que importar", "Choose what to import"), Some((tr(en, "Exports e plugins", "Exports and plugins"), &["json", "jsonl", "zip", "toml"]))),
        _ => (Pick::Folder, tr(en, "Escolha uma pasta para o Orion", "Choose a folder for Orion"), None),
    }
}

/// Pasta onde o seletor abre: a do valor atual, se ela existir.
fn start_dir(current: &str) -> Option<std::path::PathBuf> {
    let path = std::path::Path::new(current.trim());
    if current.trim().is_empty() {
        return None;
    }
    if path.is_dir() {
        return Some(path.to_path_buf());
    }
    path.parent().filter(|p| p.is_dir()).map(std::path::Path::to_path_buf)
}

/// Abre o seletor nativo neste processo, preso à janela do primeiro uso. Antes o pedido ia ao processo
/// principal, que abria um PowerShell sem direito de vir para a frente: no Windows o seletor ficava atrás
/// desta janela e o botão parecia não fazer nada. Cancelar deixa o campo como está.
fn choose(mut st: Signal<Form>, field: Field, key: &'static str) {
    if st.read().busy {
        return;
    }
    let window = dioxus::desktop::window();
    spawn(async move {
        let (en, which, current) = {
            let f = st.read();
            let which = if field == Field::ImportPath && f.import_kind == "skills" { "vault" } else { key };
            (f.language == "en", which, f.get(field).to_string())
        };
        let (pick, title, filter) = pick_for(which, en);
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title).set_parent(&*window.window);
        if let Some(dir) = start_dir(&current) {
            dialog = dialog.set_directory(dir);
        }
        if let Some((name, extensions)) = filter {
            dialog = dialog.add_filter(name, extensions);
        }
        let picked = match pick {
            Pick::Folder => dialog.pick_folder().await,
            Pick::File => dialog.pick_file().await,
            Pick::Save => dialog.set_file_name("Orion-recuperacao.txt").save_file().await,
        };
        if let Some(handle) = picked {
            st.write().input(field, handle.path().display().to_string());
        }
    });
}

/// F10.23: escolhe uma pasta no seletor nativo e põe na lista; o motivo de recusa vira o aviso da etapa.
fn choose_into(mut st: Signal<Form>, list: FolderList) {
    if !idle(&st.read()) {
        return;
    }
    let window = dioxus::desktop::window();
    spawn(async move {
        let en = st.read().language == "en";
        let title = match list {
            FolderList::Trusted => tr(en, "Escolha uma pasta confiável", "Choose a trusted folder"),
            FolderList::Blocked => tr(en, "Escolha uma pasta para bloquear", "Choose a folder to block"),
        };
        let picked = rfd::AsyncFileDialog::new().set_title(title).set_parent(&*window.window).pick_folder().await;
        if let Some(handle) = picked {
            let mut f = st.write();
            if let Err(e) = f.add_folder(list, &handle.path().display().to_string()) {
                f.error = e;
            }
        }
    });
}

fn open_link(link: Link, url: &'static str) {
    spawn(async move {
        let _ = link.call("link", json!(url)).await;
    });
}

// ---------- casca ----------

#[component]
fn App() -> Element {
    let launch = consume_context::<Launch>();
    orion_ui::use_pause_when_hidden();
    let window = use_window();
    let st = use_signal({
        let launch = launch.clone();
        move || {
            let mut f = Form::new(launch.defaults.clone());
            if launch.english {
                f.language = "en".into();
            }
            if !launch.preview {
                f.restore_draft();
            }
            if launch.start_step > 0 {
                f.step = launch.start_step.min(STEPS);
            }
            if launch.preview && f.step >= STEPS {
                f.code = Some("ORION-7K2Q-M9XD-4TRB-81HF-WE6C".into());
            }
            f
        }
    });
    {
        let window = window.clone();
        use_hook(move || {
            center(&window);
            round_corners(&window);
        });
    }
    // Na tela final a constelação inteira se ilumina (clarão).
    use_effect(move || {
        if st.read().step >= STEPS {
            document::eval("window.orionSky&&window.orionSky.setLit(6);");
        }
    });

    let f = st.read();
    let en = f.language == "en";
    let step = f.step;
    let done = step >= STEPS;
    let counter = if done {
        tr(en, "Tudo pronto", "All set").to_string()
    } else {
        tr(en, &format!("Etapa {} de {STEPS}", step + 1), &format!("Step {} of {STEPS}", step + 1)).to_string()
    };
    let link = launch.link.clone();
    let w_close = window.clone();
    let l_key = launch.link.clone();
    let w_key = window.clone();
    let onkey = move |e: KeyboardEvent| {
        if e.key() == Key::Enter {
            let (done, last) = {
                let f = st.read();
                (f.step >= STEPS, f.step + 1 == STEPS)
            };
            if done {
                finish(st, &l_key, &w_key);
            } else if last {
                save(st, l_key.clone());
            } else {
                go_next(st);
            }
        }
    };
    rsx! {
        div { class: "shell", tabindex: "0", autofocus: true, onkeydown: onkey,
            TitleBar { title: "Orion", version: env!("CARGO_PKG_VERSION"), on_close: move |_| {
                w_close.close();
            } }
            div { class: "body",
                SkyPane { by: tr(en, "por", "by"), counter, star: STARS[step.min(STEPS)] }
                div { class: "pane",
                    Steps { step: step + 1, total: STEPS, all_done: done }
                    div { class: "stage", key: "{step}",
                        match step {
                            0 => rsx! { StepAccount { st } },
                            1 => rsx! { StepSecurity { st } },
                            2 => rsx! { StepNotes { st, link: link.clone() } },
                            3 => rsx! { StepKeys { st, link: link.clone() } },
                            4 => rsx! { StepLinks { st, link: link.clone() } },
                            5 => rsx! { StepImport { st, link: link.clone() } },
                            _ => rsx! { StepDone { st, link: link.clone() } },
                        }
                    }
                    Footer { st, link: link.clone() }
                }
            }
        }
    }
}

#[component]
fn Footer(st: Signal<Form>, link: Link) -> Element {
    let window = use_window();
    let f = st.read();
    let en = f.language == "en";
    let done = f.step >= STEPS;
    let last = f.step + 1 == STEPS;
    let caption = if done {
        tr(en, "Seu Orion está configurado", "Your Orion is set up")
    } else if (2..=5).contains(&f.step) {
        tr(en, "Pode pular e ajustar depois em Configurações", "You can skip and adjust later in Settings")
    } else {
        ""
    };
    let label = if done {
        tr(en, "Começar a usar", "Start using Orion")
    } else if last {
        if f.busy { tr(en, "Preparando…", "Preparing…") } else { tr(en, "Concluir", "Finish") }
    } else {
        tr(en, "Continuar", "Continue")
    };
    let enabled = done || idle(&f);
    let err = f.error.clone();
    let l = link.clone();
    rsx! {
        if !err.is_empty() {
            p { class: "hint bad errline", "{err}" }
        }
        div { class: "foot",
            span { class: "cap2", "{caption}" }
            if f.step > 0 && !done {
                button { class: "btn quiet", disabled: !enabled, onclick: move |_| go_back(st), {tr(en, "Voltar", "Back")} }
            }
            button { class: "btn primary", disabled: !enabled, onclick: move |_| {
                    if done { finish(st, &l, &window) } else if last { save(st, l.clone()) } else { go_next(st) }
                },
                "{label}"
                svg { class: "arr", view_box: "0 0 12 12", path { d: "M2 6h8M6.5 2.5L10 6l-3.5 3.5" } }
            }
        }
    }
}

// ---------- peças ----------

#[component]
fn Head(n: usize, topic: String, title: String, lead: String) -> Element {
    rsx! {
        p { class: "eyebrow", "{n:02} / {STEPS:02} · {topic}" }
        h1 { "{title}" }
        if !lead.is_empty() {
            p { class: "lead", "{lead}" }
        }
    }
}

#[component]
fn TextField(label: String, value: String, placeholder: String, secret: bool, disabled: bool, on_input: EventHandler<String>) -> Element {
    rsx! {
        div { class: "fld",
            label { class: "label", "{label}" }
            input { class: "inp", r#type: if secret { "password" } else { "text" }, placeholder: "{placeholder}", value: "{value}",
                disabled, spellcheck: false, autocomplete: "off",
                oninput: move |e| on_input.call(e.value()),
                onkeydown: move |e| e.stop_propagation() }
        }
    }
}

#[component]
fn PathField(label: String, value: String, placeholder: String, note: String, disabled: bool, choose_label: String, on_input: EventHandler<String>, on_choose: EventHandler<()>) -> Element {
    rsx! {
        div { class: "fld",
            label { class: "label", "{label}" }
            div { class: "pf",
                input { class: "inp mono", r#type: "text", placeholder: "{placeholder}", value: "{value}", disabled, spellcheck: false,
                    oninput: move |e| on_input.call(e.value()),
                    onkeydown: move |e| e.stop_propagation() }
                button { class: "btn ghost", disabled, onclick: move |_| on_choose.call(()), "{choose_label}" }
            }
            if !note.is_empty() {
                p { class: "note", "{note}" }
            }
        }
    }
}

#[component]
fn Toggle(title: String, sub: String, on: bool, disabled: bool, toggle: EventHandler<()>) -> Element {
    rsx! {
        button { class: "opt", role: "switch", aria_checked: "{on}", disabled, onclick: move |_| toggle.call(()),
            div { b { "{title}" } if !sub.is_empty() { span { "{sub}" } } }
            i { class: if on { "sw on" } else { "sw" } }
        }
    }
}

#[component]
fn Chips(options: Vec<(String, String)>, current: String, disabled: bool, pick: EventHandler<String>) -> Element {
    rsx! {
        div { class: "chips",
            for (id, label) in options {
                {
                    let on = id == current;
                    rsx! { button { key: "{id}", class: if on { "chip on" } else { "chip" }, disabled, onclick: move |_| pick.call(id.clone()), "{label}" } }
                }
            }
        }
    }
}

fn status_line(f: &Form, key: &str, en: bool) -> Element {
    match f.tests.get(key) {
        Some(s) if s == OK_TEXT => rsx! { p { class: "msg ok", i { class: "dot" } {tr(en, "Conexão verificada", "Connection verified")} } },
        Some(s) => rsx! { p { class: "msg bad", i { class: "dot warn" } "{s}" } },
        None => rsx! {},
    }
}

// ---------- etapas ----------

#[component]
fn StepAccount(st: Signal<Form>) -> Element {
    let f = st.read();
    let en = f.language == "en";
    let off = !idle(&f);
    rsx! {
        Head { n: 1, topic: tr(en, "Conta", "Account"), title: tr(en, "Sua conta", "Your account"), lead: tr(en, "Fica só neste computador.", "Stays only on this computer.") }
        TextField { label: tr(en, "Usuário", "Username"), value: f.user.clone(), placeholder: "seu_usuario", secret: false, disabled: off,
            on_input: move |v| st.write().input(Field::User, v) }
        TextField { label: tr(en, "Como devo chamar você?", "What should I call you?"), value: f.name.clone(), placeholder: tr(en, "Seu nome", "Your name"), secret: false, disabled: off,
            on_input: move |v| st.write().input(Field::Name, v) }
        div { class: "fld",
            label { class: "label", {tr(en, "Idioma", "Language")} }
            Chips { options: vec![("pt-BR".into(), "Português".into()), ("en".into(), "English".into())], current: f.language.clone(), disabled: off,
                pick: move |v: String| st.write().input(Field::Language, v) }
        }
        div { class: "opts",
            Toggle { title: tr(en, "Iniciar com o Windows", "Start with Windows"), sub: tr(en, "Minimizado na bandeja", "Minimized to the tray"), on: f.autostart, disabled: f.busy,
                toggle: move |_| { let v = st.read().autostart; st.write().autostart = !v; } }
        }
    }
}

#[component]
fn StepSecurity(st: Signal<Form>) -> Element {
    let f = st.read();
    let en = f.language == "en";
    let off = !idle(&f);
    let cipher_note = if f.cipher_available {
        String::new()
    } else {
        tr(en, "Esta versão não inclui cifra; desmarque para continuar.", "This build has no encryption; turn it off to continue.").to_string()
    };
    rsx! {
        Head { n: 2, topic: tr(en, "Segurança", "Security"), title: tr(en, "Segurança", "Security"), lead: tr(en, "Uma senha abre sua conta e seus dados.", "One password opens your account and data.") }
        div { class: "two",
            TextField { label: tr(en, "Senha", "Password"), value: f.password.clone(), placeholder: tr(en, "12 caracteres ou mais", "12 characters or more"), secret: true, disabled: off,
                on_input: move |v| st.write().input(Field::Password, v) }
            TextField { label: tr(en, "Confirmar", "Confirm"), value: f.confirmation.clone(), placeholder: tr(en, "Repita a senha", "Repeat the password"), secret: true, disabled: off,
                on_input: move |v| st.write().input(Field::Confirmation, v) }
        }
        div { class: "opts",
            Toggle { title: tr(en, "Cifrar meu banco com esta senha", "Encrypt my database with this password"), sub: cipher_note, on: f.encrypted, disabled: f.busy,
                toggle: move |_| { let v = st.read().encrypted; st.write().encrypted = !v; } }
            Toggle { title: tr(en, "Entrar com o Windows Hello", "Sign in with Windows Hello"),
                sub: if f.hello_available { tr(en, "A senha fica no cofre do Windows e é liberada após o Hello.", "Your password stays in the Windows vault and is released after Hello.").to_string() } else { tr(en, "Indisponível neste computador.", "Unavailable on this computer.").to_string() },
                on: f.hello, disabled: f.busy || !f.hello_available,
                toggle: move |_| { let v = st.read().hello; st.write().hello = !v; } }
        }
        PathField { label: tr(en, "Cópia do código de recuperação (opcional)", "Recovery code copy (optional)"), value: f.recovery.clone(), placeholder: tr(en, "Um pen drive, por exemplo", "A USB drive, for example"),
            note: tr(en, "O código aparece na tela ao final. Guarde-o fora da pasta de dados.", "The code is shown at the end. Keep it outside the data folder."), disabled: off,
            choose_label: tr(en, "Escolher", "Choose"),
            on_input: move |v| st.write().input(Field::Recovery, v),
            on_choose: move |_| choose(st, Field::Recovery, "recovery") }
    }
}

#[component]
fn StepNotes(st: Signal<Form>, link: Link) -> Element {
    let f = st.read();
    let en = f.language == "en";
    let off = !idle(&f);
    let l3 = link.clone();
    rsx! {
        Head { n: 3, topic: tr(en, "Notas", "Notes"), title: tr(en, "Notas, projetos e pastas", "Notes, projects and folders"), lead: tr(en, "Tudo opcional.", "All optional.") }
        PathField { label: tr(en, "Vault (segundo cérebro)", "Vault (second brain)"), value: f.vault.clone(), placeholder: tr(en, "Pasta do vault", "Vault folder"), note: "", disabled: off,
            choose_label: tr(en, "Escolher", "Choose"),
            on_input: move |v| st.write().input(Field::Vault, v), on_choose: move |_| choose(st, Field::Vault, "vault") }
        PathField { label: tr(en, "Pasta dos projetos", "Projects folder"), value: f.projects.clone(), placeholder: tr(en, "Seus repositórios", "Your repositories"), note: "", disabled: off,
            choose_label: tr(en, "Escolher", "Choose"),
            on_input: move |v| st.write().input(Field::Projects, v), on_choose: move |_| choose(st, Field::Projects, "projects") }
        div { class: "fld",
            label { class: "label", {tr(en, "Token do GitHub", "GitHub token")} }
            div { class: "pf",
                input { class: "inp", r#type: "password", placeholder: tr(en, "Salvo no cofre do sistema", "Saved in the system vault"), value: "{f.get(Field::Secret(\"ORION_GITHUB_TOKEN\"))}", disabled: off,
                    oninput: move |e| st.write().input(Field::Secret("ORION_GITHUB_TOKEN"), e.value()),
                    onkeydown: move |e| e.stop_propagation() }
                button { class: "btn ghost", onclick: move |_| open_link(l3.clone(), "https://github.com/settings/tokens"), {tr(en, "Criar token ↗", "Create token ↗")} }
            }
        }
        FolderPicker { label: tr(en, "Pastas confiáveis", "Trusted folders"),
            note: tr(en, "O Orion grava nelas sem pedir confirmação. Documentos, Downloads, Área de trabalho e a pasta dos projetos já entram.", "Orion writes to them without asking. Documents, Downloads, Desktop and the projects folder are already in."),
            empty: tr(en, "Só as padrão.", "Only the defaults."), items: f.trusted.clone(), disabled: off, en,
            on_add: move |_| choose_into(st, FolderList::Trusted), on_remove: move |p: String| st.write().remove_folder(FolderList::Trusted, &p) }
        FolderPicker { label: tr(en, "Pastas bloqueadas", "Blocked folders"),
            note: tr(en, "Nada é lido nem gravado nelas, com ou sem autorização, e as notas do vault dentro delas saem da busca.", "Nothing is read or written there, with or without approval, and vault notes inside them leave search."),
            empty: tr(en, "Nenhuma.", "None."), items: f.blocked.clone(), disabled: off, en,
            on_add: move |_| choose_into(st, FolderList::Blocked), on_remove: move |p: String| st.write().remove_folder(FolderList::Blocked, &p) }
    }
}

/// F10.23: lista de pastas da etapa de notas, com Adicionar e um x por pasta. Mudar depois fica em
/// Configurações › Permissões › Pastas.
#[component]
fn FolderPicker(label: String, note: String, empty: String, items: Vec<String>, disabled: bool, en: bool, on_add: EventHandler<()>, on_remove: EventHandler<String>) -> Element {
    let remove = tr(en, "Tirar da lista", "Remove from the list");
    rsx! {
        div { class: "fld folders",
            div { class: "fh",
                label { class: "label", "{label}" }
                button { class: "btn ghost sm", disabled, onclick: move |_| on_add.call(()), {tr(en, "Adicionar", "Add")} }
            }
            p { class: "note", "{note}" }
            if items.is_empty() {
                p { class: "fempty", "{empty}" }
            } else {
                ul { class: "flist",
                    for p in items {
                        {
                            let path = p.clone();
                            rsx! {
                                li { key: "{p}",
                                    span { class: "fp", title: "{p}", "{p}" }
                                    button { class: "fx", title: "{remove}", aria_label: "{remove}", disabled, onclick: move |_| on_remove.call(path.clone()),
                                        svg { view_box: "0 0 12 12", path { d: "M3 3l6 6M9 3l-6 6" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn StepKeys(st: Signal<Form>, link: Link) -> Element {
    let f = st.read();
    let en = f.language == "en";
    let off = !idle(&f);
    rsx! {
        Head { n: 4, topic: tr(en, "Chaves", "Keys"), title: tr(en, "Chaves de IA", "AI keys"), lead: tr(en, "Só as que você já usa. O resto fica para depois.", "Only the ones you already use. The rest can wait.") }
        div { class: "keys",
            for &(id, name, key, url) in PROVIDERS {
                {
                    let (l1, l2) = (link.clone(), link.clone());
                    let value = f.get(Field::Secret(key)).to_string();
                    let has = !value.is_empty();
                    let testing = f.testing == Some(key);
                    let ok = f.tests.get(key).is_some_and(|s| s == OK_TEXT);
                    let bad = f.tests.get(key).filter(|s| *s != OK_TEXT).cloned();
                    rsx! {
                        div { key: "{key}", class: "kr",
                            span { class: "kn", "{name}" }
                            input { class: "inp", r#type: "password", placeholder: tr(en, "Chave de API", "API key"), value: "{value}", disabled: off, spellcheck: false,
                                oninput: move |e| st.write().input(Field::Secret(key), e.value()),
                                onkeydown: move |e| e.stop_propagation() }
                            button { class: "btn quiet sm", onclick: move |_| open_link(l1.clone(), url), {tr(en, "Obter ↗", "Get ↗")} }
                            button { class: "btn ghost sm", disabled: off || !has, onclick: move |_| test_key(st, l2.clone(), id, key),
                                if testing { {tr(en, "Testando…", "Testing…")} } else { {tr(en, "Testar", "Test")} } }
                            i { class: if ok { "dot" } else if bad.is_some() { "dot warn" } else { "dot off" } }
                            if let Some(msg) = bad.as_ref() {
                                p { class: "kmsg", "{msg}" }
                            }
                        }
                    }
                }
            }
        }
        p { class: "hint", {tr(en, "Cada teste consulta apenas o provedor escolhido.", "Each test contacts only the chosen provider.")} }
    }
}

#[component]
fn StepLinks(st: Signal<Form>, link: Link) -> Element {
    let f = st.read();
    let en = f.language == "en";
    let off = !idle(&f);
    let token: Signal<u64> = use_signal(|| 0);
    let waiting = f.testing == Some("drive");
    let (l_test, l_drive, l_oauth) = (link.clone(), link.clone(), link.clone());
    let tg = "ORION_TELEGRAM_TOKEN";
    rsx! {
        if orion_ui::TELEGRAM_LIGADO {
            Head { n: 5, topic: "TELEGRAM · BACKUP", title: tr(en, "Telegram e backup", "Telegram and backup"), lead: tr(en, "Tudo opcional.", "All optional.") }
        } else {
            Head { n: 5, topic: "BACKUP", title: tr(en, "Backup", "Backup"), lead: tr(en, "Tudo opcional.", "All optional.") }
        }
        // M3 adiada: sem o Telegram, a etapa pede só o backup (orion_ui::TELEGRAM_LIGADO)
        if orion_ui::TELEGRAM_LIGADO {
        div { class: "two",
            TextField { label: tr(en, "Token do bot", "Bot token"), value: f.get(Field::Secret(tg)).to_string(), placeholder: "BotFather", secret: true, disabled: off,
                on_input: move |v| st.write().input(Field::Secret(tg), v) }
            TextField { label: tr(en, "Seu ID", "Your ID"), value: f.telegram_users.clone(), placeholder: "123456789", secret: false, disabled: off,
                on_input: move |v| st.write().input(Field::TelegramUsers, v) }
        }
        div { class: "inline",
            button { class: "btn ghost sm", disabled: off || f.get(Field::Secret(tg)).is_empty(), onclick: move |_| test_key(st, l_test.clone(), "telegram", tg),
                if f.testing == Some(tg) { {tr(en, "Testando…", "Testing…")} } else { {tr(en, "Testar bot", "Test bot")} } }
            {status_line(&f, tg, en)}
        }
        div { class: "opts",
            Toggle { title: tr(en, "Pedir código do Telegram ao entrar", "Ask for a Telegram code at sign-in"), sub: "", on: f.telegram_2fa, disabled: f.busy,
                toggle: move |_| { let v = st.read().telegram_2fa; st.write().telegram_2fa = !v; } }
        }
        }
        PathField { label: tr(en, "Pasta das cópias locais", "Local backup folder"), value: f.backup.clone(), placeholder: tr(en, "Cifradas com sua senha · últimas 7", "Encrypted with your password · last 7"), note: "", disabled: off,
            choose_label: tr(en, "Escolher", "Choose"),
            on_input: move |v| st.write().input(Field::Backup, v), on_choose: move |_| choose(st, Field::Backup, "backup") }
        div { class: "drive",
            div { class: "dh",
                b { "Google Drive" }
                if f.drive_connected {
                    span { class: "msg ok", i { class: "dot" } {tr(en, "Conectado", "Connected")} }
                    button { class: "btn quiet sm", onclick: move |_| st.write().drive_connected = false, {tr(en, "Só cópia local", "Local copies only")} }
                } else if waiting {
                    span { class: "msg", {tr(en, "Aguardando o Google…", "Waiting for Google…")} }
                    button { class: "btn ghost sm", onclick: move |_| cancel_drive(st, token), {tr(en, "Cancelar", "Cancel")} }
                } else {
                    button { class: "btn ghost sm", disabled: off || f.drive_client.is_empty(), onclick: move |_| connect_drive(st, l_drive.clone(), token), {tr(en, "Conectar", "Connect")} }
                }
            }
            if waiting || f.drive_connected {
                p { class: "note", {tr(en, "Autorize no navegador; a espera termina em 3 minutos.", "Authorize in your browser; waiting ends in 3 minutes.")} }
            } else {
                div { class: "two",
                    TextField { label: tr(en, "ID do cliente OAuth", "OAuth client ID"), value: f.drive_client.clone(), placeholder: "…apps.googleusercontent.com", secret: false, disabled: off,
                        on_input: move |v| st.write().input(Field::DriveClient, v) }
                    TextField { label: tr(en, "Segredo", "Secret"), value: f.drive_secret.clone(), placeholder: "", secret: true, disabled: off,
                        on_input: move |v| st.write().input(Field::DriveSecret, v) }
                }
                button { class: "btn quiet sm", onclick: move |_| open_link(l_oauth.clone(), "https://console.cloud.google.com/apis/credentials"), {tr(en, "Configurar OAuth ↗", "Set up OAuth ↗")} }
            }
            {status_line(&f, "drive", en)}
        }
    }
}

#[component]
fn StepImport(st: Signal<Form>, link: Link) -> Element {
    let f = st.read();
    let en = f.language == "en";
    let off = !idle(&f);
    let l_add = link.clone();
    let kinds: Vec<(String, String)> = vec![("history".into(), tr(en, "Histórico", "History").into()), ("mcp".into(), "MCP".into()), ("plugin".into(), "Plugin ZIP".into()), ("skills".into(), "Skills".into())];
    let sources: Vec<(String, String)> = ["Claude", "Codex", "ChatGPT"].iter().map(|s| (s.to_string(), s.to_string())).collect();
    let detected: Vec<(usize, String)> = f.detected.iter().enumerate().map(|(i, d)| (i, format!("{} · {}", d["source"].as_str().unwrap_or(""), d["kind"].as_str().unwrap_or("")))).collect();
    rsx! {
        Head { n: 6, topic: tr(en, "Importação", "Import"), title: tr(en, "Ferramentas e importação", "Tools and import"), lead: tr(en, "Você escolhe uma vez; pode mudar depois nas Configurações.", "Choose once; change it later in Settings.") }
        div { class: "opts",
            Toggle { title: tr(en, "Autorizar todas as ferramentas sem confirmar cada ação", "Authorize all tools without confirming each action"),
                sub: tr(en, "Abre apps, executa comandos, lê e altera arquivos e usa a web, inclusive após ler conteúdo externo. Vale neste computador até você desligar em Configurações › Ferramentas.", "Opens apps, runs commands, reads and changes files and uses the web, even after reading external content. Applies on this computer until you turn it off in Settings › Tools."),
                on: f.authorize_tools, disabled: f.busy,
                toggle: move |_| { let v = st.read().authorize_tools; st.write().authorize_tools = !v; } }
        }
        p { class: "hint", {tr(en, "Não ativa voz, câmera, captura contínua nem integrações sem configuração. Pânico e registros de ações continuam ativos.", "Does not turn on voice, camera, continuous capture or unconfigured integrations. Panic and action logs stay on.")} }
        p { class: "eyebrow sub", {tr(en, "Importar", "Import")} }
        p { class: "lead", {tr(en, "Traga o que já existe. Nada é executado nem ativado.", "Bring what already exists. Nothing runs or turns on.")} }
        div { class: "fld",
            Chips { options: kinds, current: f.import_kind.clone(), disabled: off, pick: move |v: String| st.write().input(Field::ImportKind, v) }
        }
        if f.import_kind == "history" {
            div { class: "fld",
                Chips { options: sources, current: f.import_source.clone(), disabled: off, pick: move |v: String| st.write().input(Field::ImportSource, v) }
            }
            TextField { label: tr(en, "Projeto existente no vault", "Existing project in the vault"), value: f.import_project.clone(), placeholder: "Orion", secret: false, disabled: off,
                on_input: move |v| st.write().input(Field::ImportProject, v) }
        }
        PathField { label: tr(en, "Arquivo ou pasta", "File or folder"), value: f.import_path.clone(), placeholder: tr(en, "Escolha o que importar", "Choose what to import"), note: "", disabled: off,
            choose_label: tr(en, "Escolher", "Choose"),
            on_input: move |v| st.write().input(Field::ImportPath, v), on_choose: move |_| choose(st, Field::ImportPath, "import_path") }
        if !detected.is_empty() {
            div { class: "chips found",
                for (i, label) in detected {
                    button { key: "{i}", class: "chip", disabled: off, onclick: move |_| {
                            let mut f = st.write();
                            if let Some(v) = f.detected.get(i).cloned() {
                                f.import_path = v["path"].as_str().unwrap_or("").into();
                                f.import_kind = v["kind"].as_str().unwrap_or("").into();
                                f.import_source = v["source"].as_str().unwrap_or("").into();
                            }
                        }, "{label}" }
                }
            }
        }
        div { class: "inline",
            button { class: "btn ghost sm", disabled: off || f.import_path.is_empty(), onclick: move |_| preview_import(st, l_add.clone()),
                if f.testing == Some("import") { {tr(en, "Conferindo…", "Checking…")} } else { {tr(en, "Conferir e adicionar", "Review and add")} } }
            {status_line(&f, "import", en)}
        }
        for (i, item) in f.imports.iter().enumerate() {
            div { key: "{i}", class: "imp",
                div {
                    b { "{item[\"kind\"].as_str().unwrap_or(\"\")} · {item[\"count\"]} {tr(en, \"itens\", \"items\")}" }
                    small { "{item[\"description\"].as_str().unwrap_or(\"\")}" }
                }
                button { class: "btn quiet sm", disabled: f.busy, onclick: move |_| {
                        let mut f = st.write();
                        if i < f.imports.len() { f.imports.remove(i); f.save_draft(); }
                    }, {tr(en, "Remover", "Remove")} }
            }
        }
    }
}

#[component]
fn StepDone(st: Signal<Form>, link: Link) -> Element {
    let f = st.read();
    let en = f.language == "en";
    let code = f.code.clone().unwrap_or_default();
    let english = en;
    let l = link.clone();
    rsx! {
        p { class: "eyebrow", {tr(en, "Pronto", "Done")} }
        h1 { {tr(en, "Tudo pronto", "All set")} }
        p { class: "lead", {tr(en, "Guarde seu código de recuperação.", "Keep your recovery code.")} }
        div { class: "code", "{code}" }
        p { class: "hint", {tr(en, "Ele abre seus dados se você esquecer a senha. Anote ou guarde fora deste computador. Não será mostrado de novo.", "It opens your data if you forget the password. Write it down or keep it off this computer. It won't be shown again.")} }
        div { class: "inline",
            button { class: "btn ghost sm", onclick: move |_| {
                    let (l, code) = (l.clone(), code.clone());
                    spawn(async move {
                        if let Err(e) = l.call("imprimir", json!({"code":code,"english":english})).await {
                            st.write().error = e;
                        }
                    });
                }, {tr(en, "Imprimir código", "Print code")} }
        }
        if f.warnings > 0 {
            p { class: "hint bad", {tr(en, "Algumas chaves não foram salvas; cadastre depois em Configurações.", "Some keys were not saved; add them later in Settings.")} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_campo_abre_o_seletor_certo() {
        for key in ["vault", "projects", "backup"] {
            assert_eq!(pick_for(key, false).0, Pick::Folder);
        }
        let (pick, _, filter) = pick_for("recovery", false);
        assert_eq!(pick, Pick::Save);
        assert_eq!(filter.unwrap().1, &["txt"]);
        let (pick, _, filter) = pick_for("import_path", true);
        assert_eq!(pick, Pick::File);
        assert_eq!(filter.unwrap().1, &["json", "jsonl", "zip", "toml"]);
    }

    #[test]
    fn seletor_abre_na_pasta_do_valor_atual() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str().unwrap();
        assert_eq!(start_dir(root), Some(dir.path().to_path_buf()));
        let file = dir.path().join("Orion-recuperacao.txt");
        assert_eq!(start_dir(file.to_str().unwrap()), Some(dir.path().to_path_buf()));
        assert_eq!(start_dir(""), None);
        assert_eq!(start_dir("   "), None);
        assert_eq!(start_dir(&dir.path().join("nao/existe/x").to_string_lossy()), None);
    }
}
