// Extensão do Orion (F19.07): salva a página aberta ou a seleção no vault, pela ponte local do Orion.
// O que a página mostra é dado: a extensão só lê o texto e manda ao Orion deste computador, que grava
// uma nota. Nada vai para outro endereço.
import { PORTA_PADRAO, codigoValido, endereco, mensagemDeErro, montarCaptura, paginaSuportada, portaValida } from "./captura.js";

const MENU_PAGINA = "orion-pagina";
const MENU_SELECAO = "orion-selecao";
const PRAZO_MS = 15000;

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({ id: MENU_PAGINA, title: "Salvar página no Orion", contexts: ["page", "link", "image"] });
    chrome.contextMenus.create({ id: MENU_SELECAO, title: "Salvar seleção no Orion", contexts: ["selection"] });
  });
});

chrome.action.onClicked.addListener((aba) => salvar(aba, "auto"));
chrome.commands.onCommand.addListener((comando, aba) => {
  if (comando === "salvar" && aba) salvar(aba, "auto");
});
chrome.contextMenus.onClicked.addListener((info, aba) => {
  if (!aba) return;
  if (info.menuItemId === MENU_PAGINA) salvar(aba, "pagina");
  if (info.menuItemId === MENU_SELECAO) salvar(aba, "selecao", info.selectionText);
});

// Roda dentro da página (mundo isolado da extensão). Precisa ser autocontida.
function lerPagina() {
  const selecao = window.getSelection ? String(window.getSelection()) : "";
  const raiz = document.querySelector("article") || document.querySelector("main") || document.body;
  return { url: location.href, titulo: document.title, selecao, texto: raiz ? raiz.innerText : "" };
}

async function configuracao() {
  const { porta, codigo } = await chrome.storage.local.get(["porta", "codigo"]);
  return { porta: portaValida(porta) ?? PORTA_PADRAO, codigo: codigo ?? "" };
}

async function avisar(abaId, ok, mensagem) {
  try {
    await chrome.action.setBadgeBackgroundColor({ tabId: abaId, color: ok ? "#2e7d32" : "#c62828" });
    await chrome.action.setBadgeText({ tabId: abaId, text: ok ? "✓" : "!" });
    await chrome.action.setTitle({ tabId: abaId, title: `Orion: ${mensagem}` });
    setTimeout(() => {
      chrome.action.setBadgeText({ tabId: abaId, text: "" }).catch(() => {});
      chrome.action.setTitle({ tabId: abaId, title: "Salvar no Orion" }).catch(() => {});
    }, 6000);
  } catch {
    // a aba pode ter fechado
  }
}

async function salvar(aba, modo, selecaoDoMenu) {
  if (!paginaSuportada(aba.url)) {
    return avisar(aba.id, false, "só páginas http e https.");
  }
  const { porta, codigo } = await configuracao();
  if (!codigoValido(codigo)) {
    await avisar(aba.id, false, "falta o código. Abra as opções da extensão.");
    return chrome.runtime.openOptionsPage();
  }
  let dados;
  try {
    const [resultado] = await chrome.scripting.executeScript({ target: { tabId: aba.id }, func: lerPagina });
    dados = resultado?.result;
  } catch {
    // páginas protegidas do navegador e da loja não deixam ler
    dados = null;
  }
  if (!dados) {
    if (modo === "selecao" && selecaoDoMenu) {
      dados = { url: aba.url, titulo: aba.title, selecao: selecaoDoMenu, texto: "" };
    } else {
      return avisar(aba.id, false, "o navegador não deixa ler esta página.");
    }
  }
  // seleção dentro de um quadro (iframe): a página principal não a vê, mas o menu traz o texto
  if (modo === "selecao" && !String(dados.selecao ?? "").trim() && selecaoDoMenu) {
    dados = { ...dados, selecao: selecaoDoMenu };
  }
  let pedido;
  try {
    pedido = montarCaptura(modo, dados);
  } catch (e) {
    return avisar(aba.id, false, e.message);
  }
  const controle = new AbortController();
  const prazo = setTimeout(() => controle.abort(), PRAZO_MS);
  try {
    const r = await fetch(endereco(porta, "/v1/captura"), {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${codigo.trim()}` },
      body: JSON.stringify(pedido),
      signal: controle.signal,
      credentials: "omit",
      cache: "no-store",
    });
    const corpo = await r.json().catch(() => null);
    if (r.ok) {
      await avisar(aba.id, true, pedido.tipo === "selecao" ? "seleção salva no vault." : "página salva no vault.");
    } else {
      await avisar(aba.id, false, mensagemDeErro(r.status, corpo));
    }
  } catch {
    await avisar(aba.id, false, "o Orion não respondeu. Ligue a ponte em Configurações › Memória e fontes.");
  } finally {
    clearTimeout(prazo);
  }
}
