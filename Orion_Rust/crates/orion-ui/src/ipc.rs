//! Canal das janelas (processo filho) com o processo principal: uma linha JSON por mensagem.
//!
//! Principal → filho: `{"init":{…}}` na primeira linha, depois `{"id":N,"ok":…}` ou `{"id":N,"err":"…"}` e
//! avisos sem pedido `{"ev":…}`. Filho → principal: `{"id":N,"op":…,"arg":…}`. O id `0` é aviso sem
//! resposta, então os pedidos começam em `1`.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

type Reply = Box<dyn FnOnce(Result<Value, String>) + Send>;
type Pending = Arc<parking_lot::Mutex<HashMap<u64, Reply>>>;

const SEM_RESPOSTA: &str = "O Orion principal fechou ou não respondeu. Feche esta janela e abra o Orion de novo.";

/// Lado do filho. `PartialEq` compara a identidade do canal (para as props do Dioxus).
#[derive(Clone)]
pub struct Channel {
    next: Arc<AtomicU64>,
    pending: Pending,
}

impl PartialEq for Channel {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pending, &other.pending)
    }
}

impl Channel {
    /// Lê a linha `init` do stdin e passa a atender respostas numa thread própria. `on_event` recebe os
    /// avisos `{"ev":…}`.
    pub fn connect(on_event: impl Fn(Value) + Send + 'static) -> Result<(Self, Value), String> {
        let mut first = String::new();
        std::io::stdin().lock().read_line(&mut first).map_err(|e| e.to_string())?;
        let init: Value = serde_json::from_str(first.trim()).map_err(|e| e.to_string())?;
        let defaults = init.get("init").cloned().ok_or("falta a linha init")?;
        let ch = Self::default();
        let pending = ch.pending.clone();
        std::thread::spawn(move || serve(std::io::stdin().lock(), &pending, on_event));
        Ok((ch, defaults))
    }

    fn send(line: &Value) -> bool {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{line}").and_then(|()| out.flush()).is_ok()
    }

    fn request(&self, op: &str, arg: Value, reply: Reply) {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.pending.lock().insert(id, reply);
        if !Self::send(&json!({"id":id,"op":op,"arg":arg})) {
            if let Some(reply) = self.pending.lock().remove(&id) {
                reply(Err(SEM_RESPOSTA.into()));
            }
        }
    }

    /// Envia o pedido e espera a resposta.
    pub async fn call(&self, op: &str, arg: Value) -> Result<Value, String> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.request(op, arg, Box::new(move |r| {
            let _ = tx.send(r);
        }));
        rx.await.map_err(|_| SEM_RESPOSTA.to_string())?
    }

    /// Como [`Channel::call`], bloqueando a thread que chama (fora da thread de interface).
    pub fn call_blocking(&self, op: &str, arg: Value) -> Result<Value, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.request(op, arg, Box::new(move |r| {
            let _ = tx.send(r);
        }));
        rx.recv().map_err(|_| SEM_RESPOSTA.to_string())?
    }

    /// Avisa o principal sem esperar resposta.
    pub fn notify(&self, op: &str, arg: Value) {
        Self::send(&json!({"id":0,"op":op,"arg":arg}));
    }
}

impl Default for Channel {
    fn default() -> Self {
        Self { next: Arc::new(AtomicU64::new(0)), pending: Default::default() }
    }
}

/// Mensagens JSON lidas linha a linha até o canal fechar. Linha que não é UTF-8 nem JSON é pulada: com
/// `lines()` uma única linha de bytes estranhos (log de outra biblioteca no mesmo stdout, por exemplo)
/// encerrava a leitura e o canal morria calado, e a interface passava a mostrar "não respondeu".
pub fn json_lines(mut reader: impl BufRead) -> impl Iterator<Item = Value> {
    let mut buf = Vec::new();
    std::iter::from_fn(move || loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {
                if let Ok(v) = std::str::from_utf8(&buf).map_err(|_| ()).and_then(|t| serde_json::from_str::<Value>(t.trim()).map_err(|_| ())) {
                    return Some(v);
                }
            }
        }
    })
}

/// Lê as linhas do principal até o canal fechar: aviso `{"ev":…}` vai para `on_event`, resposta vai para o
/// pedido de mesmo id (em qualquer ordem). Quando o canal fecha, os pedidos ainda pendentes falham.
fn serve(reader: impl BufRead, pending: &Pending, on_event: impl Fn(Value)) {
    for v in json_lines(reader) {
        if v.get("ev").is_some() {
            on_event(v);
            continue;
        }
        if let Some(reply) = v["id"].as_u64().and_then(|id| pending.lock().remove(&id)) {
            reply(parse_reply(&v));
        }
    }
    // principal fechou o canal: nada mais responde, então os pedidos pendentes falham
    for (_, reply) in pending.lock().drain() {
        reply(Err(SEM_RESPOSTA.into()));
    }
}

/// `{"err":"…"}` vira `Err`; senão `ok` (ou `null`).
pub fn parse_reply(v: &Value) -> Result<Value, String> {
    match v.get("err").and_then(Value::as_str) {
        Some(e) => Err(e.to_string()),
        None => Ok(v.get("ok").cloned().unwrap_or(Value::Null)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resposta_com_erro_ou_valor() {
        assert_eq!(parse_reply(&json!({"id":1,"ok":{"a":1}})), Ok(json!({"a":1})));
        assert_eq!(parse_reply(&json!({"id":1,"err":"falhou"})), Err("falhou".into()));
        assert_eq!(parse_reply(&json!({"id":1})), Ok(Value::Null));
    }

    #[test]
    fn linha_estranha_nao_derruba_o_canal() {
        let mut entrada = b"{\"id\":1,\"ok\":1}\n".to_vec();
        entrada.extend_from_slice(b"log \xff\xfe sem utf-8\n");
        entrada.extend_from_slice(b"texto solto\n");
        entrada.extend_from_slice(b"{\"id\":2,\"ok\":\"S\xc3\xa3o Paulo\"}");
        let lidas: Vec<Value> = json_lines(&entrada[..]).collect();
        assert_eq!(lidas, vec![json!({"id":1,"ok":1}), json!({"id":2,"ok":"São Paulo"})]);
    }

    #[test]
    fn primeiro_pedido_nunca_usa_o_id_de_aviso() {
        let ch = Channel::default();
        // sem stdout de verdade o envio pode falhar; o que importa é o id reservado
        ch.request("x", Value::Null, Box::new(|_| {}));
        assert_eq!(ch.next.load(Ordering::Relaxed), 1);
        assert!(!ch.pending.lock().contains_key(&0));
    }

    fn guarda(pending: &Pending, id: u64) -> std::sync::mpsc::Receiver<Result<Value, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        pending.lock().insert(id, Box::new(move |r| {
            let _ = tx.send(r);
        }));
        rx
    }

    #[test]
    fn respostas_fora_de_ordem_chegam_ao_pedido_certo_e_avisos_vao_a_parte() {
        let pending: Pending = Default::default();
        let (um, dois, tres) = (guarda(&pending, 1), guarda(&pending, 2), guarda(&pending, 3));
        let entrada = concat!(
            "{\"id\":2,\"ok\":\"segundo\"}\n",
            "{\"ev\":\"acao\",\"nome\":\"paleta\"}\n",
            "{\"id\":1,\"err\":\"negado\"}\n",
            "{\"id\":7,\"ok\":\"sem dono\"}\n",
        );
        let avisos = std::sync::Mutex::new(vec![]);
        serve(entrada.as_bytes(), &pending, |v| avisos.lock().unwrap().push(v));
        assert_eq!(dois.recv().unwrap(), Ok(json!("segundo")));
        assert_eq!(um.recv().unwrap(), Err("negado".into()));
        assert_eq!(tres.recv().unwrap(), Err(SEM_RESPOSTA.into()), "canal fechou sem resposta: o pedido falha, não fica preso");
        assert_eq!(avisos.into_inner().unwrap(), vec![json!({"ev":"acao","nome":"paleta"})]);
        assert!(pending.lock().is_empty());
    }

    #[test]
    fn resposta_repetida_nao_chama_o_pedido_duas_vezes() {
        let pending: Pending = Default::default();
        let rx = guarda(&pending, 1);
        serve("{\"id\":1,\"ok\":1}\n{\"id\":1,\"ok\":2}\n".as_bytes(), &pending, |_| {});
        assert_eq!(rx.recv().unwrap(), Ok(json!(1)));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn ids_dos_pedidos_crescem_sem_repetir() {
        let ch = Channel::default();
        for _ in 0..3 {
            ch.request("x", Value::Null, Box::new(|_| {}));
        }
        assert_eq!(ch.next.load(Ordering::Relaxed), 3);
        let outro = ch.clone();
        assert!(ch == outro, "clone é o mesmo canal");
        assert!(ch != Channel::default());
    }
}
