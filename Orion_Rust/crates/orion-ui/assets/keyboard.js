// Navegação por teclado comum a todas as janelas em Dioxus: foco nas camadas (menus e diálogos).
// Delegado no documento, como o stackyard.js: a interface monta e desmonta camadas o tempo todo.
// - Ao abrir uma camada, o foco entra nela (campo com autofocus, item marcado ou o primeiro controle).
// - Tab e Shift+Tab circulam dentro da camada aberta; não escapam para a janela atrás.
// - Em menus, setas para cima e para baixo, Home e End andam entre os itens.
// - Ao fechar, o foco volta para o controle que abriu a camada.
// Esc continua com cada tela (fecha a camada certa); aqui nada aprova nem executa.
(function () {
  'use strict';
  if (window.__orionKeyboard) return; window.__orionKeyboard = true;

  var LAYER = '[role="dialog"],[role="menu"],.mz-pop';
  var MENU = '[role="menu"],.mz-pop';
  var FOCUSABLE = 'a[href],button:not([disabled]),input:not([disabled]):not([type="hidden"]),select:not([disabled]),' +
    'textarea:not([disabled]),[tabindex]:not([tabindex="-1"]),[contenteditable="true"]';

  function visible(el) {
    if (!el.isConnected) return false;
    var s = getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && (el.offsetWidth > 0 || el.offsetHeight > 0);
  }
  function focusables(root) {
    return Array.prototype.filter.call(root.querySelectorAll(FOCUSABLE), function (el) {
      return visible(el) && !el.closest('[inert]');
    });
  }
  // camada de cima: a última aberta que não contém outra aberta (um diálogo dentro das Configurações vence o painel)
  function top() {
    var open = Array.prototype.filter.call(document.querySelectorAll(LAYER), visible);
    for (var i = open.length - 1; i >= 0; i--) {
      var inner = false;
      for (var j = 0; j < open.length; j++) if (j !== i && open[i].contains(open[j])) { inner = true; break; }
      if (!inner) return open[i];
    }
    return null;
  }

  var known = [];        // camadas já vistas, com o foco de antes de abrir
  function enter(layer) {
    if (layer.contains(document.activeElement)) return;
    var items = focusables(layer);
    var pick = layer.querySelector('[autofocus]') || layer.querySelector('.on:not([disabled])') || items[0];
    if (pick && items.indexOf(pick) < 0) pick = items[0];
    if (pick) pick.focus({ preventScroll: false });
    else { if (!layer.hasAttribute('tabindex')) layer.setAttribute('tabindex', '-1'); layer.focus(); }
  }
  function sync() {
    // camadas que fecharam: devolve o foco a quem abriu, se o foco ficou sem dono
    known = known.filter(function (k) {
      if (k.layer.isConnected && visible(k.layer)) return true;
      var lost = !document.activeElement || document.activeElement === document.body || !document.activeElement.isConnected ||
        k.layer.contains(document.activeElement);
      if (lost && k.back && k.back.isConnected && visible(k.back)) k.back.focus({ preventScroll: true });
      return false;
    });
    var t = top();
    if (t && !known.some(function (k) { return k.layer === t; })) {
      known.push({ layer: t, back: document.activeElement });
      enter(t);
    }
  }
  var queued = false;
  function queue() { if (!queued) { queued = true; requestAnimationFrame(function () { queued = false; sync(); }); } }
  new MutationObserver(queue).observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'] });

  document.addEventListener('keydown', function (e) {
    var t = top();
    if (!t || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey) return;
    var items = focusables(t), i = items.indexOf(document.activeElement);
    if (e.key === 'Tab') {
      if (!items.length) { e.preventDefault(); return; }
      if (i < 0) { e.preventDefault(); items[e.shiftKey ? items.length - 1 : 0].focus(); return; }
      if (!e.shiftKey && i === items.length - 1) { e.preventDefault(); items[0].focus(); }
      else if (e.shiftKey && i === 0) { e.preventDefault(); items[items.length - 1].focus(); }
      return;
    }
    if (!t.matches(MENU) || !items.length) return;
    var tag = document.activeElement && document.activeElement.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA') return;
    var n = -1;
    if (e.key === 'ArrowDown') n = i < 0 ? 0 : (i + 1) % items.length;
    else if (e.key === 'ArrowUp') n = i < 0 ? items.length - 1 : (i - 1 + items.length) % items.length;
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = items.length - 1;
    if (n >= 0) { e.preventDefault(); items[n].focus(); }
  }, true);
})();
