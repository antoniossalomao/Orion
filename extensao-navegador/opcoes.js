import { PORTA_PADRAO, codigoValido, endereco, mensagemDeErro, portaValida } from "./captura.js";

const campoCodigo = document.getElementById("codigo");
const campoPorta = document.getElementById("porta");
const situacao = document.getElementById("situacao");

function mostrar(texto, ok) {
  situacao.textContent = texto;
  situacao.className = ok ? "ok" : "erro";
}

async function carregar() {
  const { porta, codigo } = await chrome.storage.local.get(["porta", "codigo"]);
  campoPorta.value = String(portaValida(porta) ?? PORTA_PADRAO);
  campoCodigo.value = codigo ?? "";
}

function lerCampos() {
  const codigo = campoCodigo.value.trim();
  const porta = portaValida(campoPorta.value);
  if (!codigoValido(codigo)) throw new Error("O código começa com orion-token-. Gere um no Orion e cole aqui.");
  if (porta === null) throw new Error("A porta vai de 1024 a 65535.");
  return { codigo, porta };
}

document.getElementById("salvar").addEventListener("click", async () => {
  try {
    await chrome.storage.local.set(lerCampos());
    mostrar("Salvo.", true);
  } catch (e) {
    mostrar(e.message, false);
  }
});

document.getElementById("testar").addEventListener("click", async () => {
  let campos;
  try {
    campos = lerCampos();
  } catch (e) {
    return mostrar(e.message, false);
  }
  try {
    const r = await fetch(endereco(campos.porta, "/v1/ping"), {
      headers: { Authorization: `Bearer ${campos.codigo}` },
      credentials: "omit",
      cache: "no-store",
    });
    const corpo = await r.json().catch(() => null);
    if (!r.ok) return mostrar(mensagemDeErro(r.status, corpo), false);
    mostrar(corpo?.vault ? "Conectado ao Orion." : "Conectado, mas o Orion ainda não tem vault definido.", !!corpo?.vault);
  } catch {
    mostrar("O Orion não respondeu. Confira se a ponte está ligada e a porta.", false);
  }
});

carregar();
