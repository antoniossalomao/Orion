// Rode com: node --test extensao-navegador/testes/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX_TEXTO, codigoValido, cortar, endereco, mensagemDeErro, montarCaptura, paginaSuportada, portaValida } from "../captura.js";

test("porta só de 1024 a 65535", () => {
  assert.equal(portaValida("47823"), 47823);
  assert.equal(portaValida(" 2000 "), 2000);
  for (const p of ["80", "70000", "abc", "", null, "1.5"]) assert.equal(portaValida(p), null, String(p));
});

test("código do Orion", () => {
  assert.ok(codigoValido("orion-token-AbC_12-x"));
  for (const c of ["", "orion-token-", "token-abc", "orion-token-a b", "orion-token-<script>"]) assert.ok(!codigoValido(c), c);
});

test("só páginas http e https", () => {
  assert.ok(paginaSuportada("https://exemplo.com/a"));
  assert.ok(paginaSuportada("http://exemplo.com"));
  for (const u of ["chrome://settings", "file:///C:/a.txt", "about:blank", "edge://newtab", "javascript:alert(1)", "lixo"]) assert.ok(!paginaSuportada(u), u);
});

test("a extensão só fala com 127.0.0.1", () => {
  assert.equal(endereco(47823, "/v1/captura"), "http://127.0.0.1:47823/v1/captura");
});

test("auto usa a seleção quando há, senão a página", () => {
  const dados = { url: "https://a.b/", titulo: "T", selecao: "  trecho ", texto: "página inteira" };
  assert.deepEqual(montarCaptura("auto", dados), { tipo: "selecao", url: "https://a.b/", titulo: "T", texto: "trecho" });
  assert.equal(montarCaptura("auto", { ...dados, selecao: "" }).tipo, "pagina");
  assert.equal(montarCaptura("pagina", dados).texto, "página inteira");
  assert.throws(() => montarCaptura("selecao", { ...dados, selecao: " " }));
});

test("texto grande é cortado no limite do Orion, com aviso", () => {
  const grande = "a".repeat(MAX_TEXTO + 10);
  const r = cortar(grande);
  assert.ok(r.length <= MAX_TEXTO);
  assert.ok(r.endsWith("60 mil caracteres]"));
  assert.equal(cortar("curto"), "curto");
  // não parte um emoji ao meio
  const emojis = "😀".repeat(MAX_TEXTO);
  const corte = cortar(emojis);
  assert.ok(corte.length <= MAX_TEXTO);
  assert.ok(!/[\ud800-\udbff](?![\udc00-\udfff])/.test(corte));
});

test("mensagens de erro", () => {
  assert.match(mensagemDeErro(401, null), /Código inválido/);
  assert.equal(mensagemDeErro(422, { erro: "nada selecionado" }), "nada selecionado");
  assert.equal(mensagemDeErro(500, null), "O Orion recusou (500).");
});
