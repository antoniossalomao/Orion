// Pausa das animações (esfera, céu, constelação, grafo da memória) com a janela escondida ou minimizada.
// O Rust avisa por `OrionPausa.definir(true|false)` (orion-ui: use_pause_when_hidden); a página escondida pelo
// próprio WebView (`document.hidden`) também conta. Parado, o laço não agenda quadro nenhum: o próximo fica
// guardado e só roda quando a janela volta, sem gastar processador nem placa de vídeo no meio tempo.
(function () {
  'use strict';
  if (window.OrionPausa) return;
  var parada = !!window.__orionOculta, fila = [];
  function oculta() { return parada || document.hidden; }
  function solta() {
    if (oculta() || !fila.length) return;
    var f = fila; fila = [];
    for (var i = 0; i < f.length; i++) requestAnimationFrame(f[i]);
  }
  window.OrionPausa = {
    oculta: oculta,
    // Agenda o próximo quadro de um laço; com a janela escondida, guarda-o (uma vez só) até ela voltar.
    quadro: function (f) {
      if (!oculta()) { requestAnimationFrame(f); return; }
      if (fila.indexOf(f) < 0) fila.push(f);
    },
    definir: function (v) { parada = !!v; window.__orionOculta = parada; solta(); }
  };
  document.addEventListener('visibilitychange', solta);
})();
