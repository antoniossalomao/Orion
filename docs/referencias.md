# Referências técnicas

> Pesquisas, crates candidatos por área e modelos do Hugging Face (com licença). Algumas linhas descrevem escolhas da época da migração.

## Onde estão as pesquisas (no vault, `03 Recursos/Pesquisa Técnica/`)

- **Orion - matriz de portabilidade para Rust:** módulo a módulo, com classes F (fácil), M (médio), D (difícil) e X (sem equivalente).
- **Repositórios de referência para o Orion em Rust (2026-10-14):** 19 repositórios, com bibliotecas candidatas e referências de arquitetura.
- **Pesquisa ampla de projetos e bibliotecas em Rust para o Orion (2026-10-14):** organizada por módulo.
- **Pesquisa ampla II - links de referência em Rust para o Orion (2026-10-14):** mais de 150 links.
- **Pesquisa ampla III - Hugging Face para o Orion (2026-10-14):** 23 páginas verificadas quanto à licença e ao idioma; cerca de 100 links.

## Candidatos em Rust, por área

| Área | Candidatos | Observação |
|---|---|---|
| UI | iced (escolhido em 14/10/2026; trocado por Dioxus em 10–11/12/2026), Slint (plano B), egui (referência) | egui descartado para a UI final; PhotoCraft e EffectCraft mostram que egui sustenta app grande com GPU |
| Grafo | wgpu | Canvas nativo |
| Memória | rusqlite com FTS5; cel-memory-sqlite (sqlite-vec e FTS) | sqlite-vec não carrega no Python do macOS; validar antes |
| Embeddings e rerank | fastembed-rs (BGE-M3 denso, esparso e ColBERT, via `ort`) | Comparar com o Python na mesma base |
| Palavra de ativação | oww-rs (openWakeWord em tract) | Modelo oficial é não comercial (ver 8.3) |
| VAD | silero (ONNX) | MIT nos espelhos |
| STT | whisper-rs (whisper.cpp) | Pesos ggml, não GGUF |
| Áudio | cpal, rubato (reamostragem para 16 kHz) | |
| Provedores | rust-genai, rig | Licença do rig a confirmar |
| MCP | rmcp (SDK oficial) | |
| Telegram | teloxide | |
| Plataforma | tray-icon, global-hotkey, arboard, notify-rust (mac), windows (toast), keyring | |
| Captura e automação de janelas | xcap, windows-capture, uiautomation, winocr | |
| Documentos | pdf-extract, rust_xlsxwriter, calamine | |
| Código de referência | huggingface/candle (Safetensors, GGUF, GGML), mistral.rs (Candle, API compatível com OpenAI e Anthropic) | kalosm, rust-bert e oxidized-transformers citados, sem análise |

## Modelos no Hugging Face (verificados quanto à licença, salvo indicação)

Esta tabela é uma pesquisa de candidatos, não uma lista de modelos instalados. O catálogo distribuído está em `orion-local/src/catalog.json`; o candidato Orion sintético e um smoke GGUF CPU já existem. WER e velocidade dos demais modelos continuam sendo números dos autores, sem validação no notebook.

| Área | Modelo | Licença | Nota |
|---|---|---|---|
| STT PT-BR | `nvidia/parakeet-tdt-0.6b-v3` | CC-BY-4.0 | Português incluído, com treino em PT europeu; detecta o idioma; GGUF só via NeMo-Speech.cpp |
| STT em Rust | `ggerganov/whisper.cpp` (ggml, large-v3-turbo) | MIT | Para `whisper-rs` |
| STT streaming PT-BR | `ottema/nemotron-3.5-asr-ptbr` | OpenMDW-1.1 | Chunks de 80 ms a 1,12 s; WER normalizado CORAA 20,96 (Whisper large-v3: 25,15) |
| TTS PT-BR | `hexgrad/Kokoro-82M` (vozes `pf_dora`, `pm_alex`, `pm_santa`) | Apache-2.0 | ONNX só por terceiros |
| TTS com clonagem | `ResembleAI/Chatterbox-Multilingual-pt-br` | MIT | Clonar só a própria voz ou de quem autorizou |
| TTS leve | `edwixx/rapido-tts` | Apache-2.0 | 21M parâmetros, uma voz, pesos PyTorch |
| TTS Piper | `rhasspy/piper-voices`, voz `pt_BR-faber` | MIT (repo); dados CC0 | Biblioteca Piper é GPL (busca) |
| Palavra de ativação | `davidscripka/openwakeword` | **CC-BY-NC-SA-4.0** | Não comercial; a página liga a licença a datasets de termos restritivos |
| VAD | `TEN-framework/ten-vad` | Apache-2.0 com condições extras | ONNX, bibliotecas C e WASM; entrada em 16 kHz |
| VAD (espelhos do Silero) | `deepghs/silero-vad-onnx`, `mijuanlo/silero-vad-onnx` | MIT | Upstream do snakers4 não aberto |
| Palmas | `andrelgomes/yamnet-onnx` (classe 58, `Clapping`) | Apache-2.0 | Janela de cerca de 1 s (de memória); só confirma uma janela |
| Teste de palmas | `ashraq/esc50` (classe `clapping`) | CC BY-NC | Só teste local |
| Embeddings | `BAAI/bge-m3` | MIT | Mais de 100 idiomas; 8192 tokens; denso, esparso e multi-vetor |
| Embeddings (alternativa) | `Qwen/Qwen3-Embedding-0.6B` | Apache-2.0 (tag) | O cartão GGUF usa "proprietary" nos destaques: conferir |
| Embeddings não comerciais | `jinaai/jina-embeddings-v3` | CC-BY-NC-4.0 | Fora se houver distribuição |
| OCR | `ibm-granite/granite-docling-258M` | Apache-2.0 | Saídas DocTags, Markdown e HTML |
| OCR pesado | `PaddlePaddle/PaddleOCR-VL` | Apache-2.0 (busca) | 0,9B; relato de crash em CPU |
| LLM local | `HuggingFaceTB/SmolLM3-3B` | Apache-2.0 | Português entre as seis línguas nativas |
| LLM em português | `TucanoBR/Tucano-2b4` | Apache-2.0 (busca) | |
| PII antes da nuvem | `jugaadsrl/gliner2-privacy-filter-PII-multi-onnx` | Apache-2.0 | 7 idiomas, incluindo PT; ONNX |
| Tela (GUI) | `microsoft/OmniParser-v2.0` | AGPL-3.0 no detector padrão; MIT em `icon_detect_v3` e `icon_caption` | Para evitar AGPL, usar o caminho v3 |
| NER | `urchade/gliner_multi-v2.1` | Apache-2.0 | Sem ONNX oficial na página |

**Licença-alvo decidida (D07): uso pessoal (`LicenseRef-Proprietario`).** Sendo de uso pessoal estrito, os itens não comerciais de pesquisa não bloqueiam a operação local. Em caso de eventual distribuição pública futura, saem: openWakeWord oficial, ESC-50, Jina v3, OmniParser com o detector padrão e modelos de pesquisa acadêmica.


Atualização R1 (23/10/2026): o gateway limita conexão, primeira saída e inatividade separadamente, sem abortar streams ativos por duração total. Diagnósticos distinguem cabeçalhos, primeira saída e interrupção; logs incluem somente contagens e duração. Gemini rápido usa esforço baixo; a camada pesada mantém o padrão do modelo.
