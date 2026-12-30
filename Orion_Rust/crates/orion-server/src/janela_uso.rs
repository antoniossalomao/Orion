//! Páginas Uso e Modelos das Configurações: transforma o que o núcleo conta (cotas, tetos das CLIs,
//! ordem dos provedores e modelos locais) nas listas que a janela desenha (`uso.*` e `modelos.*`).
//!
//! Só mapeamento puro, sem rede nem banco. Nenhum número é inventado: o que o núcleo não informa
//! não vira barra (REGRAS.md: custo zero (sem API paga)).
use serde_json::{json, Value};

fn arr(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn txt<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Número com ponto nos milhares, como na tela: 1500 → "1.500".
fn milhar(n: i64) -> String {
    let d = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn chamadas(n: i64) -> String {
    if n == 1 {
        "1 chamada".into()
    } else {
        format!("{} chamadas", milhar(n))
    }
}

fn pct(usado: i64, limite: i64) -> i64 {
    if limite <= 0 {
        return 0;
    }
    ((100.0 * usado as f64 / limite as f64).round() as i64).clamp(0, 100)
}

/// Barras de "APIs gratuitas" a partir de `Custos::resumo` (rota `/config/cota`).
pub(crate) fn barras_cota(resumo: &Value) -> Value {
    let itens: Vec<Value> = arr(resumo)
        .iter()
        .filter(|r| !txt(r, "nome").is_empty())
        .map(|r| {
            let (usado, limite) = (r["usado"].as_i64().unwrap_or(0).max(0), r["limite"].as_i64().unwrap_or(0));
            let mes = r["periodo"] == "mes";
            let quando = if mes { "no mês" } else { "hoje" };
            let detail = if limite <= 0 {
                format!("{} {quando}, sem limite", chamadas(usado))
            } else if usado >= limite {
                (if mes { "esgotada até o dia 1º" } else { "esgotada até 00:00" }).to_string()
            } else {
                format!("{} de {} {quando}", milhar(usado), milhar(limite))
            };
            json!({"label": txt(r, "nome"), "pct": pct(usado, limite), "detail": detail})
        })
        .collect();
    json!(itens)
}

/// Nome de tela de um provedor do orçamento semanal (`cli:claude` → "Claude").
fn nome_cli(provider: &str) -> String {
    orion_ai::cli_usage::display_name(provider)
}

/// " · acaba qui 19/12 14:00" quando a projeção diz que a cota acaba antes de renovar (F13.05).
fn previsao(item: &Value) -> String {
    match (item["runs_out_at"].as_i64(), item["lasts_until_reset"].as_bool()) {
        (Some(t), _) => format!(" · acaba {}", orion_ai::cli_usage::when(t)),
        (None, Some(true)) => " · dura até renovar".to_string(),
        _ => String::new(),
    }
}

/// Barra de uma assinatura com leitura oficial da CLI (F13.02): a janela semanal mais cheia ou, sem
/// semanal, a mais cheia que houver.
fn barra_oficial(provider: &str, janelas: &[Value]) -> Option<Value> {
    let p = |w: &Value| w["percent"].as_f64().unwrap_or(0.0);
    let semanais: Vec<&Value> = janelas.iter().filter(|w| w["weekly"] == true).collect();
    let candidatas: Vec<&Value> = if semanais.is_empty() { janelas.iter().collect() } else { semanais };
    let w = candidatas.into_iter().max_by(|a, b| p(a).total_cmp(&p(b)))?;
    let pct = p(w).round().clamp(0.0, 100.0) as i64;
    let renova = w["resets_at"].as_i64().map(|t| format!(" · renova {}", orion_ai::cli_usage::when(t))).unwrap_or_default();
    let detail = if w["weekly"] == true {
        let fim = previsao(w);
        format!("{pct}% na semana, lido da CLI{}", if fim.is_empty() { renova } else { fim })
    } else if w["kind"] == "5h" {
        format!("{pct}% nas últimas 5 h, lido da CLI{renova}")
    } else {
        format!("{pct}% usado, lido da CLI{renova}")
    };
    Some(json!({"label": nome_cli(provider), "pct": pct, "detail": detail}))
}

/// Barras de "Assinaturas" a partir do orçamento semanal (rota `/budget`, campo `quotas`). Com leitura
/// oficial da CLI (F13.02) a barra mostra o uso real; sem ela, a estimativa local em chamadas, cujo teto
/// que bloqueia é 95% (`Budget::reserve`).
pub(crate) fn barras_assinaturas(quotas: &Value) -> Value {
    let itens: Vec<Value> = arr(quotas)
        .iter()
        .filter(|q| !txt(q, "provider").is_empty())
        .filter_map(|q| {
            if let Some(b) = barra_oficial(txt(q, "provider"), arr(&q["official"])) {
                return Some(b);
            }
            let (usado, semana) = (q["used"].as_i64().unwrap_or(0).max(0), q["weekly_calls"].as_i64().unwrap_or(0));
            if semana <= 0 {
                return None;
            }
            let teto = q["weekly_cap"].as_i64().unwrap_or(semana * 95 / 100);
            let detail = if usado >= teto {
                match q["reset_at"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)) {
                    Some(t) => format!("teto da semana até {}", t.with_timezone(&chrono::Local).format("%d/%m %H:%M")),
                    None => "teto da semana atingido".to_string(),
                }
            } else {
                format!("{} de {} na semana{}", milhar(usado), milhar(semana), if q["runs_out_at"].is_i64() { previsao(q) } else { String::new() })
            };
            Some(json!({"label": nome_cli(txt(q, "provider")), "pct": pct(usado, semana), "detail": detail}))
        })
        .collect();
    json!(itens)
}

/// "Ordem das APIs gratuitas": a fila do gateway (rota `/config/provedores/ordem`) com o estado da
/// cota diária de cada um (`prov:<id>` em `/config/cota`). O primeiro que ainda tem cota é o ativo.
pub(crate) fn linhas_ordem(ordem: &Value, resumo: &Value) -> Value {
    let mut ativo = false;
    let itens: Vec<Value> = arr(&ordem["ordem"])
        .iter()
        .filter_map(Value::as_str)
        .enumerate()
        .map(|(i, id)| {
            let nome = orion_ai::provedores::catalogado(id).map_or(id, |c| c.nome);
            let cota = arr(resumo).iter().find(|r| txt(r, "provedor") == format!("prov:{id}"));
            let (usado, limite) = cota.map_or((0, 0), |c| (c["usado"].as_i64().unwrap_or(0).max(0), c["limite"].as_i64().unwrap_or(0)));
            let (desc, badge, tone) = if limite > 0 && usado >= limite {
                ("Sem cota até 00:00".to_string(), "esgotada", "warn")
            } else {
                let desc = if limite > 0 {
                    format!("{} de {} chamadas hoje", milhar(usado), milhar(limite))
                } else {
                    "Chave no cofre do sistema, sem teto diário".to_string()
                };
                if ativo {
                    (desc, "configurado", "plain")
                } else {
                    ativo = true;
                    (desc, "ativo", "ok")
                }
            };
            json!({"title": format!("{} · {nome}", i + 1), "desc": desc, "badge": badge, "tone": tone})
        })
        .collect();
    json!(itens)
}

fn nome_provedor(id: &str) -> String {
    orion_ai::provedores::catalogado(id).map_or(id, |c| c.nome).to_string()
}

/// F03.04: rótulo de cada tipo de pedido na tela.
pub(crate) const TIPOS: [(&str, &str); 3] = [("rapido", "Rápido"), ("pesado", "Pesado"), ("visao", "Imagem")];

/// "Ordem por tipo de pedido": a fila efetiva de cada tipo (rota `/config/provedores/ordem`).
pub(crate) fn linhas_ordem_tipos(ordem: &Value) -> Value {
    let itens: Vec<Value> = TIPOS
        .iter()
        .filter_map(|(tipo, rotulo)| {
            let t = &ordem["por_tipo"][*tipo];
            let ids: Vec<&str> = arr(&t["ordem"]).iter().filter_map(Value::as_str).collect();
            if ids.is_empty() {
                return None;
            }
            let propria = t["propria"].as_bool().unwrap_or(false);
            let fila = ids.iter().map(|id| nome_provedor(id)).collect::<Vec<_>>().join(" → ");
            Some(json!({"title": *rotulo, "desc": fila, "badge": if propria { "própria" } else { "geral" }, "tone": if propria { "ok" } else { "plain" }}))
        })
        .collect();
    json!(itens)
}

/// Provedores para pôr na frente de um tipo de pedido (o primeiro atual não entra).
pub(crate) fn escolha_frente(ordem: &Value, tipo: &str, rotulo: &str) -> Value {
    let ids: Vec<&str> = arr(&ordem["por_tipo"][tipo]["ordem"]).iter().filter_map(Value::as_str).collect();
    let itens: Vec<Value> = ids.iter().enumerate().skip(1).map(|(i, id)| json!({"id": id, "title": nome_provedor(id), "desc": format!("Hoje é o {}º", i + 1)})).collect();
    json!({"title": format!("Pôr na frente nos pedidos: {rotulo}"), "then": format!("ordem.frente.{tipo}"), "items": itens})
}

/// A fila nova com `id` na frente; o resto na ordem efetiva de hoje.
pub(crate) fn com_na_frente(ordem: &Value, tipo: &str, id: &str) -> Option<Vec<String>> {
    let ids: Vec<String> = arr(&ordem["por_tipo"][tipo]["ordem"]).iter().filter_map(Value::as_str).map(String::from).collect();
    if !ids.iter().any(|x| x == id) {
        return None;
    }
    let mut nova = vec![id.to_string()];
    nova.extend(ids.into_iter().filter(|x| x != id));
    Some(nova)
}

/// Tipos de pedido com ordem própria, para voltar à geral.
pub(crate) fn escolha_geral(ordem: &Value) -> Value {
    let itens: Vec<Value> = TIPOS.iter().filter(|(t, _)| ordem["por_tipo"][*t]["propria"].as_bool().unwrap_or(false)).map(|(t, r)| json!({"id": t, "title": r, "desc": "Volta a seguir a ordem geral"})).collect();
    json!({"title": "Voltar à ordem geral", "then": "ordem.limpar", "items": itens})
}

/// "Visão sem internet": o modelo e o projetor escolhidos (preferências salvas).
pub(crate) fn linhas_visao(saved: &Value) -> Value {
    let nome = |campo: &str| saved[campo].as_str().filter(|p| !p.is_empty()).map(|p| std::path::Path::new(p).file_name().map_or(p.to_string(), |n| n.to_string_lossy().into_owned()));
    match (nome("local_vision_model"), nome("local_vision_mmproj")) {
        (Some(m), Some(p)) => {
            let so = saved["vision_offline"].as_bool().unwrap_or(false);
            json!([{"title": m, "desc": format!("Projetor de imagem: {p}"), "badge": if so { "só local" } else { "reserva" }, "tone": "ok"}])
        }
        _ => json!([]),
    }
}

/// "Modelo local": modelos de conversa do catálogo que estão instalados ou baixando (rota `/modelos-locais`).
pub(crate) fn linhas_locais(lista: &Value) -> Value {
    let itens: Vec<Value> = arr(&lista["modelos"])
        .iter()
        .filter(|m| txt(m, "tipo") == "llm")
        .filter_map(|m| {
            let nome = txt(m, "nome");
            let (instalado, baixando, pausado) = (m["instalado"] == true, m["baixando"] == true, m["pausado"] == true);
            // instalado e maior que a placa: o gerente de VRAM põe só parte das camadas na GPU
            let parcial = if instalado && m["cabe"] == false { " · maior que a placa: parte roda na CPU" } else { "" };
            let (desc, badge, tone) = if instalado && m["ativo"] == true {
                (format!("Em uso quando não há internet ou cota{parcial}"), "ativo", "ok")
            } else if instalado {
                (format!("Instalado, não é o modelo em uso{parcial}"), "instalado", "plain")
            } else if baixando || pausado {
                let total = m["bytes"].as_u64().unwrap_or(0);
                let feito = m["baixados"].as_u64().unwrap_or(0).min(total);
                let p = (100 * feito).checked_div(total).unwrap_or(0);
                (format!("{p}% baixado"), if baixando { "baixando" } else { "pausado" }, "plain")
            } else {
                return None;
            };
            Some(json!({"title": nome, "desc": desc, "badge": badge, "tone": tone}))
        })
        .collect();
    let mut itens = itens;
    // só com placa NVIDIA a rota manda `cuda`
    if let Some(c) = lista["cuda"].as_object() {
        let (desc, badge, tone) = if c.get("pronto") == Some(&json!(true)) {
            ("Instalada: o modelo local usa CUDA, mais rápido que o Vulkan nesta placa".to_string(), "instalada", "ok")
        } else if c.get("baixando") == Some(&json!(true)) {
            ("Baixando o pacote CUDA do release do Orion".to_string(), "baixando", "plain")
        } else if let Some(e) = c.get("erro").and_then(Value::as_str) {
            (format!("Não instalou: {e}"), "erro", "warn")
        } else {
            ("Placa NVIDIA: baixe o pacote CUDA para mais tokens por segundo que o Vulkan".to_string(), "não instalada", "plain")
        };
        itens.push(json!({"title": "Aceleração NVIDIA (CUDA)", "desc": desc, "badge": badge, "tone": tone}));
    }
    json!(itens)
}

/// Bytes em GB com vírgula, como na tela: 5_368_709_120 → "5,0 GB".
fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1_073_741_824.0).replace('.', ",")
}

fn nome_dono(dono: &str) -> &'static str {
    match dono {
        "llm" => "Modelo local",
        "whisper" => "Voz (Whisper)",
        "onnx" => "Visão (DirectML)",
        _ => "Outro",
    }
}

/// Painel de saúde: barras da VRAM (rota `/saude`). Uma por reserva do gerente, mais o que o resto do
/// computador usa e o que está livre. Sem placa conhecida, nenhuma barra (a tela diz que não há leitura).
pub(crate) fn barras_vram(saude: &Value) -> Value {
    let Some(total) = saude["gpu"]["total"].as_u64().filter(|t| *t > 0) else { return json!([]) };
    let livre = saude["gpu"]["livre"].as_u64().unwrap_or(0).min(total);
    let barra = |label: String, bytes: u64, detail: String| json!({"label": label, "pct": pct(bytes as i64, total as i64), "detail": detail});
    let mut out = vec![];
    let mut reservado = 0u64;
    for r in arr(&saude["reservas"]) {
        let bytes = r["bytes"].as_u64().unwrap_or(0);
        reservado = reservado.saturating_add(bytes);
        out.push(barra(format!("{} · {}", nome_dono(txt(r, "dono")), txt(r, "rotulo")), bytes, format!("{} reservados", gb(bytes))));
    }
    let resto = total.saturating_sub(livre).saturating_sub(reservado);
    out.push(barra("Windows, janelas e outros programas".into(), resto, gb(resto)));
    out.push(barra("Livre".into(), livre, format!("{} de {}", gb(livre), gb(total))));
    json!(out)
}

/// Painel de saúde: o que está carregado e onde (rota `/saude`).
pub(crate) fn linhas_saude(saude: &Value) -> Value {
    let mut out = vec![];
    match saude["gpu"].as_object() {
        Some(g) => {
            let total = g.get("total").and_then(Value::as_u64).unwrap_or(0);
            let livre = g.get("livre").and_then(Value::as_u64).unwrap_or(0);
            let nome = g.get("nome").and_then(Value::as_str).unwrap_or("Placa de vídeo");
            out.push(json!({"title": nome, "desc": format!("{} livres de {}", gb(livre), gb(total)), "badge": "placa de vídeo", "tone": "plain"}));
        }
        None => out.push(json!({"title": "Placa de vídeo", "desc": "Nenhuma placa dedicada detectada: o modelo local, a voz e a visão rodam na CPU", "badge": "sem placa", "tone": "warn"})),
    }
    let local = &saude["modelo_local"];
    let ram_local = saude["ram"]["modelo_local"].as_u64();
    if local["ocupado"] == true {
        out.push(json!({"title": "Modelo local", "desc": "Respondendo agora", "badge": "em uso", "tone": "ok"}));
    } else if local.is_object() {
        let camadas = local["camadas"].as_u64().unwrap_or(0);
        let total = local["total_camadas"].as_u64();
        let (onde, badge) = match total {
            _ if camadas == 0 => ("tudo na CPU".to_string(), "CPU"),
            Some(t) if camadas < t => (format!("{camadas} de {t} camadas na GPU, o resto na CPU"), "GPU + CPU"),
            _ => ("inteiro na GPU".to_string(), "GPU"),
        };
        let ram = ram_local.map(|b| format!(" · {} de RAM", gb(b))).unwrap_or_default();
        let motor = Some(txt(local, "motor")).filter(|m| !m.is_empty() && *m != "CPU").map(|m| format!(" ({m})")).unwrap_or_default();
        out.push(json!({"title": "Modelo local", "desc": format!("{} · {onde}{motor}{ram}", txt(local, "modelo")), "badge": badge, "tone": "ok"}));
    } else {
        out.push(json!({"title": "Modelo local", "desc": "Fora da memória; carrega na próxima resposta local", "badge": "descarregado", "tone": "plain"}));
    }
    for r in arr(&saude["reservas"]).iter().filter(|r| txt(r, "dono") != "llm") {
        out.push(json!({"title": nome_dono(txt(r, "dono")), "desc": format!("{} · na GPU · {} reservados", txt(r, "rotulo"), gb(r["bytes"].as_u64().unwrap_or(0))), "badge": "GPU", "tone": "ok"}));
    }
    json!(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saude_exemplo() -> Value {
        let gib = 1_073_741_824u64;
        json!({
            "gpu": {"nome": "RTX 2060 SUPER", "total": 8 * gib, "livre": 2 * gib, "nvidia": true},
            "reservas": [
                {"id": 1, "dono": "llm", "rotulo": "Qwen3-8B-Q4_K_M.gguf", "bytes": 5 * gib, "camadas": 30, "total_camadas": 36},
                {"id": 2, "dono": "whisper", "rotulo": "ggml-small.bin", "bytes": gib / 2}
            ],
            "modelo_local": {"modelo": "Qwen3-8B-Q4_K_M.gguf", "pid": 42, "camadas": 30, "total_camadas": 36, "ocupado": false, "motor": "CUDA"},
            "ram": {"total": 64 * gib, "usada": 20 * gib, "nucleo": gib, "janelas": gib / 2, "modelo_local": 2 * gib}
        })
    }

    #[test]
    fn saude_mostra_reservas_resto_e_livre() {
        let b = barras_vram(&saude_exemplo());
        let b = b.as_array().unwrap();
        assert_eq!(b.len(), 4);
        assert_eq!(b[0], json!({"label": "Modelo local · Qwen3-8B-Q4_K_M.gguf", "pct": 63, "detail": "5,0 GB reservados"}));
        assert_eq!(b[1]["label"], "Voz (Whisper) · ggml-small.bin");
        // 8 − 2 livres − 5,5 reservados
        assert_eq!(b[2]["detail"], "0,5 GB");
        assert_eq!(b[3], json!({"label": "Livre", "pct": 25, "detail": "2,0 GB de 8,0 GB"}));
        assert_eq!(barras_vram(&json!({"gpu": null})), json!([]), "sem placa, sem barra inventada");
    }

    #[test]
    fn saude_diz_onde_cada_coisa_roda() {
        let l = linhas_saude(&saude_exemplo());
        let l = l.as_array().unwrap();
        assert_eq!(l[0]["desc"], "2,0 GB livres de 8,0 GB");
        assert_eq!(l[1], json!({"title": "Modelo local", "desc": "Qwen3-8B-Q4_K_M.gguf · 30 de 36 camadas na GPU, o resto na CPU (CUDA) · 2,0 GB de RAM", "badge": "GPU + CPU", "tone": "ok"}));
        assert_eq!(l[2]["title"], "Voz (Whisper)");
        assert_eq!(l.len(), 3, "o modelo local não aparece duas vezes");
        let mut cpu = saude_exemplo();
        cpu["modelo_local"]["camadas"] = json!(0);
        assert_eq!(linhas_saude(&cpu)[1]["badge"], "CPU");
        let mut inteiro = saude_exemplo();
        inteiro["modelo_local"]["camadas"] = json!(999);
        assert_eq!(linhas_saude(&inteiro)[1]["badge"], "GPU");
        let mut ocupado = saude_exemplo();
        ocupado["modelo_local"] = json!({"ocupado": true});
        assert_eq!(linhas_saude(&ocupado)[1]["badge"], "em uso");
        let vazio = linhas_saude(&json!({"gpu": null, "reservas": [], "modelo_local": null}));
        assert_eq!(vazio[0]["tone"], "warn");
        assert_eq!(vazio[1]["badge"], "descarregado");
    }

    fn ordem_exemplo() -> Value {
        json!({"ordem": ["gemini", "groq", "cohere"], "fixa": false, "por_tipo": {
            "rapido": {"ordem": ["gemini", "groq", "cohere"], "propria": false},
            "pesado": {"ordem": ["cohere", "gemini", "groq"], "propria": true},
            "visao": {"ordem": [], "propria": false},
        }})
    }

    /// F03.04: a tela mostra a fila de cada tipo, a escolha não repete o primeiro e pôr na frente
    /// mantém o resto na ordem de hoje.
    #[test]
    fn ordem_por_tipo_na_tela() {
        let o = ordem_exemplo();
        let linhas = linhas_ordem_tipos(&o);
        assert_eq!(linhas.as_array().unwrap().len(), 2, "tipo sem provedor fica de fora");
        assert_eq!(linhas[1]["title"], "Pesado");
        assert_eq!(linhas[1]["badge"], "própria");
        assert!(linhas[1]["desc"].as_str().unwrap().starts_with("Cohere → Google AI Studio (Gemini)"));
        let pick = escolha_frente(&o, "pesado", "Pesado");
        assert_eq!(pick["then"], "ordem.frente.pesado");
        assert_eq!(pick["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect::<Vec<_>>(), ["gemini", "groq"]);
        assert_eq!(com_na_frente(&o, "pesado", "groq").unwrap(), ["groq", "cohere", "gemini"]);
        assert!(com_na_frente(&o, "pesado", "zai").is_none());
        let geral = escolha_geral(&o);
        assert_eq!(geral["items"].as_array().unwrap().len(), 1);
        assert_eq!(geral["items"][0]["id"], "pesado");
    }

    #[test]
    fn visao_local_na_tela() {
        assert_eq!(linhas_visao(&json!({})), json!([]));
        assert_eq!(linhas_visao(&json!({"local_vision_model": "C:/m/moondream2.gguf"})), json!([]), "sem projetor, nada");
        let l = linhas_visao(&json!({"local_vision_model": "/m/moondream2.gguf", "local_vision_mmproj": "/m/moondream2-mmproj.gguf", "vision_offline": true}));
        assert_eq!(l[0]["title"], "moondream2.gguf");
        assert_eq!(l[0]["badge"], "só local");
    }

    #[test]
    fn milhar_como_na_tela() {
        assert_eq!(milhar(0), "0");
        assert_eq!(milhar(930), "930");
        assert_eq!(milhar(1500), "1.500");
        assert_eq!(milhar(1_234_567), "1.234.567");
        assert_eq!(chamadas(1), "1 chamada");
        assert_eq!(chamadas(2000), "2.000 chamadas");
    }

    #[test]
    fn cota_vira_barra_sem_inventar() {
        let r = json!([
            {"provedor":"gateway","nome":"Gateway de modelos","usado":930,"limite":1500,"periodo":"dia","pct":62,"estado":"ok"},
            {"provedor":"groq","nome":"Groq (transcrição)","usado":2000,"limite":2000,"periodo":"dia","pct":100,"estado":"estourada"},
            {"provedor":"brave","nome":"Brave Search","usado":2500,"limite":2000,"periodo":"mes","pct":125,"estado":"estourada"},
            {"provedor":"gemini","nome":"Gemini (busca, embeddings, imagem)","usado":7,"limite":0,"periodo":"dia","pct":0,"estado":"sem_limite"},
            {"provedor":"x","nome":"","usado":1,"limite":1}
        ]);
        let b = barras_cota(&r);
        let b = b.as_array().unwrap();
        assert_eq!(b.len(), 4, "item sem nome fica de fora");
        assert_eq!(b[0], json!({"label":"Gateway de modelos","pct":62,"detail":"930 de 1.500 hoje"}));
        assert_eq!(b[1]["detail"], "esgotada até 00:00");
        assert_eq!(b[1]["pct"], 100);
        assert_eq!(b[2]["detail"], "esgotada até o dia 1º");
        assert_eq!(b[2]["pct"], 100, "barra não passa de 100");
        assert_eq!(b[3], json!({"label":"Gemini (busca, embeddings, imagem)","pct":0,"detail":"7 chamadas hoje, sem limite"}));
        assert_eq!(barras_cota(&Value::Null), json!([]));
    }

    #[test]
    fn assinaturas_mostram_estimativa_e_teto() {
        let q = json!([
            {"provider":"cli:claude","used":82,"weekly_calls":200,"weekly_cap":190,"reset_at":1_800_000_000},
            {"provider":"cli:codex","used":190,"weekly_calls":200,"weekly_cap":190,"reset_at":1_800_000_000},
            {"provider":"cli:gemini","used":0,"weekly_calls":0}
        ]);
        let b = barras_assinaturas(&q);
        let b = b.as_array().unwrap();
        assert_eq!(b.len(), 2, "sem teto semanal não há barra");
        assert_eq!(b[0], json!({"label":"Claude","pct":41,"detail":"82 de 200 na semana"}));
        assert_eq!(b[1]["label"], "Codex");
        assert!(b[1]["detail"].as_str().unwrap().starts_with("teto da semana até "));
        assert_eq!(nome_cli("cli:gemini"), "Gemini CLI");
        assert_eq!(nome_cli("groq"), "groq");
        assert_eq!(barras_assinaturas(&json!([])), json!([]));
    }

    #[test]
    fn ordem_marca_o_ativo_e_a_esgotada() {
        let ordem = json!({"ordem":["groq","gemini","cohere"],"fixa":false});
        let resumo = json!([
            {"provedor":"prov:groq","usado":1000,"limite":1000},
            {"provedor":"prov:gemini","usado":930,"limite":1500}
        ]);
        let l = linhas_ordem(&ordem, &resumo);
        let l = l.as_array().unwrap();
        assert_eq!(l.len(), 3);
        assert_eq!(l[0], json!({"title":"1 · Groq","desc":"Sem cota até 00:00","badge":"esgotada","tone":"warn"}));
        assert_eq!(l[1], json!({"title":"2 · Google AI Studio (Gemini)","desc":"930 de 1.500 chamadas hoje","badge":"ativo","tone":"ok"}));
        assert_eq!(l[2], json!({"title":"3 · Cohere","desc":"Chave no cofre do sistema, sem teto diário","badge":"configurado","tone":"plain"}));
        assert_eq!(linhas_ordem(&json!({"ordem":[]}), &Value::Null), json!([]));
        assert_eq!(linhas_ordem(&json!({"ordem":["novo"]}), &Value::Null)[0]["title"], "1 · novo");
    }

    #[test]
    fn locais_so_os_de_conversa_presentes() {
        let m = json!({"pasta":"/x","modelos":[
            {"id":"a","nome":"Qwen 2.5 7B","tipo":"llm","bytes":100,"instalado":true,"ativo":true,"baixando":false,"pausado":false,"baixados":0},
            {"id":"b","nome":"Llama 3.2 3B","tipo":"llm","bytes":100,"instalado":true,"ativo":false},
            {"id":"c","nome":"Phi","tipo":"llm","bytes":200,"instalado":false,"baixando":true,"baixados":50},
            {"id":"d","nome":"Mistral","tipo":"llm","bytes":200,"instalado":false,"pausado":true,"baixados":300},
            {"id":"e","nome":"Gemma","tipo":"llm","bytes":200,"instalado":false},
            {"id":"f","nome":"Whisper","tipo":"stt","bytes":200,"instalado":true}
        ]});
        let l = linhas_locais(&m);
        let l = l.as_array().unwrap();
        assert_eq!(l.len(), 4, "não instalado e não-conversa ficam de fora");
        assert_eq!(l[0], json!({"title":"Qwen 2.5 7B","desc":"Em uso quando não há internet ou cota","badge":"ativo","tone":"ok"}));
        assert_eq!(l[1]["badge"], "instalado");
        assert_eq!(l[2], json!({"title":"Phi","desc":"25% baixado","badge":"baixando","tone":"plain"}));
        assert_eq!(l[3]["desc"], "100% baixado");
        assert_eq!(l[3]["badge"], "pausado");
        assert_eq!(linhas_locais(&Value::Null), json!([]));
        let grande = json!({"modelos":[{"id":"g","nome":"Qwen 3 14B","tipo":"llm","instalado":true,"ativo":true,"cabe":false}]});
        assert_eq!(linhas_locais(&grande)[0]["desc"], "Em uso quando não há internet ou cota · maior que a placa: parte roda na CPU");
        // pacote CUDA: só aparece com placa NVIDIA (a rota manda `cuda`)
        let cuda = |c: Value| linhas_locais(&json!({"modelos": [], "cuda": c}));
        assert_eq!(cuda(json!({"pronto": true}))[0]["badge"], "instalada");
        assert_eq!(cuda(json!({"pronto": false, "baixando": true}))[0]["badge"], "baixando");
        assert_eq!(cuda(json!({"pronto": false, "erro": "SHA-256 de orion-cuda.zip não confere"}))[0]["tone"], "warn");
        assert_eq!(cuda(json!({"pronto": false}))[0]["badge"], "não instalada");
        assert_eq!(linhas_locais(&json!({"modelos": [], "cuda": null})), json!([]));
    }
}
