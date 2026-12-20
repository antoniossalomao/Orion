// Lógica pura da extensão (sem chrome.*), para os testes rodarem no Node.
// A extensão só fala com o Orion deste computador: http://127.0.0.1:<porta> (REGRAS.md: ponte do
// navegador só em 127.0.0.1, com código seu, e só grava captura no vault).

export const PORTA_PADRAO = 47823;
// Igual ao limite do Orion (orion-core/src/captura_navegador.rs).
export const MAX_TEXTO = 60000;
export const PREFIXO_CODIGO = "orion-token-";
const AVISO_CORTE = "\n\n[cortado pela extensão: a página passa de 60 mil caracteres]";

/** Porta válida (1024 a 65535) ou `null`. */
export function portaValida(valor) {
  const n = Number(String(valor ?? "").trim());
  return Number.isInteger(n) && n >= 1024 && n <= 65535 ? n : null;
}

/** O código gerado em Configurações do Orion começa com `orion-token-`. */
export function codigoValido(codigo) {
  const c = String(codigo ?? "").trim();
  return c.startsWith(PREFIXO_CODIGO) && c.length > PREFIXO_CODIGO.length && c.length <= 220 && /^[A-Za-z0-9_-]+$/.test(c);
}

/** Só páginas http e https; a ponte recusa o resto. */
export function paginaSuportada(url) {
  try {
    const u = new URL(url);
    return u.protocol === "http:" || u.protocol === "https:";
  } catch {
    return false;
  }
}

/** Corta o texto no limite e avisa na própria nota. Conta em unidades UTF-16, que nunca é menos que o Orion conta. */
export function cortar(texto) {
  const t = String(texto ?? "");
  if (t.length <= MAX_TEXTO) return t;
  let fim = MAX_TEXTO - AVISO_CORTE.length;
  // não parte um par substituto (emoji) ao meio
  const c = t.charCodeAt(fim - 1);
  if (c >= 0xd800 && c <= 0xdbff) fim -= 1;
  return t.slice(0, fim) + AVISO_CORTE;
}

/**
 * O pedido para a ponte. `modo`: "selecao", "pagina" ou "auto" (a seleção, se houver; senão a página).
 * `dados`: { url, titulo, selecao, texto } lidos da aba.
 */
export function montarCaptura(modo, dados) {
  const selecao = String(dados?.selecao ?? "").trim();
  const usarSelecao = modo === "selecao" || (modo === "auto" && selecao !== "");
  if (usarSelecao && selecao === "") throw new Error("Nada selecionado.");
  return {
    tipo: usarSelecao ? "selecao" : "pagina",
    url: String(dados?.url ?? ""),
    titulo: String(dados?.titulo ?? "").slice(0, 300),
    texto: cortar(usarSelecao ? selecao : dados?.texto),
  };
}

export function endereco(porta, caminho) {
  return `http://127.0.0.1:${porta}${caminho}`;
}

/** Frase curta para o erro que a ponte devolveu. */
export function mensagemDeErro(status, corpo) {
  const erro = corpo && typeof corpo.erro === "string" ? corpo.erro : "";
  if (status === 401) return "Código inválido. Gere um novo no Orion e cole nas opções.";
  if (erro) return erro;
  return `O Orion recusou (${status}).`;
}
