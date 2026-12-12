// Comportamento dos componentes da Stackyard adaptados ao Orion (ver stackyard.css). Delegado no documento:
// a interface em Dioxus monta e desmonta elementos o tempo todo, então nada é preso a um nó específico.
(function () {
  'use strict';
  if (window.__orionStackyard) return; window.__orionStackyard = true;
  var reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;

  // ---- holofote: posição do ponteiro dentro do cartão ----
  var SPOT = '.wk-card,.wk-proj,.xc,.bg-card,.login .card,.model,.chk,.row,.mz-node';
  document.addEventListener('pointermove', function (e) {
    var c = e.target && e.target.closest && e.target.closest(SPOT); if (!c) return;
    var r = c.getBoundingClientRect();
    c.style.setProperty('--sx', (e.clientX - r.left) + 'px'); c.style.setProperty('--sy', (e.clientY - r.top) + 'px');
  }, { passive: true });

  // ---- dica: o title vira data-sy-tip e aparece numa bolha do próprio Orion ----
  var tip = null, timer = 0, cur = null;
  function bubble() { if (!tip) { tip = document.createElement('div'); tip.className = 'sy-tip'; tip.setAttribute('role', 'tooltip'); tip.id = 'sy-tip'; document.body.appendChild(tip); } return tip; }
  function adopt(el) {
    var t = el.getAttribute('title');
    if (t) { el.setAttribute('data-sy-tip', t); el.removeAttribute('title'); if (!el.getAttribute('aria-label') && !el.textContent.trim()) el.setAttribute('aria-label', t); }
    return el.getAttribute('data-sy-tip');
  }
  function show(el) {
    var text = adopt(el); if (!text || !el.isConnected) return;
    var b = bubble(); b.textContent = text; b.className = 'sy-tip';
    var r = el.getBoundingClientRect(), w = b.offsetWidth, h = b.offsetHeight, below = r.top < h + 16;
    var x = Math.max(8, Math.min(window.innerWidth - w - 8, r.left + r.width / 2 - w / 2));
    var y = below ? r.bottom + 8 : r.top - h - 8;
    b.style.left = x + 'px'; b.style.top = y + 'px'; if (below) b.classList.add('below');
    el.setAttribute('aria-describedby', 'sy-tip');
    requestAnimationFrame(function () { b.classList.add('on'); });
  }
  function hide() { clearTimeout(timer); if (tip) tip.classList.remove('on'); if (cur) cur.removeAttribute('aria-describedby'); cur = null; }
  document.addEventListener('pointerover', function (e) {
    var el = e.target && e.target.closest && e.target.closest('[title],[data-sy-tip]');
    if (el === cur) return; hide(); if (!el) return;
    adopt(el); cur = el; timer = setTimeout(function () { if (cur === el) show(el); }, 420);
  });
  document.addEventListener('pointerout', function (e) { if (cur && !(e.relatedTarget && cur.contains(e.relatedTarget))) hide(); });
  document.addEventListener('focusin', function (e) {
    var el = e.target && e.target.closest && e.target.closest('[title],[data-sy-tip]');
    if (!el || !el.matches(':focus-visible')) return; hide(); cur = el; show(el);
  });
  document.addEventListener('focusout', hide);
  document.addEventListener('pointerdown', hide, true);
  document.addEventListener('keydown', function (e) { if (e.key === 'Escape') hide(); }, true);
  window.addEventListener('blur', hide);
  document.addEventListener('scroll', hide, true);

  // ---- indicador deslizante: segmentos e abas ----
  var PILL = '.seg,.wk-seg,.ov-seg,.mz-tabs,.xtabs';
  function place(c) {
    var a = c.querySelector(':scope > .on');
    if (!a) { c.style.setProperty('--po', '0'); return; }
    var first = !c.hasAttribute('data-sy-pill');
    if (first) c.setAttribute('data-sy-pill', '');
    c.style.setProperty('--px', a.offsetLeft + 'px'); c.style.setProperty('--py', a.offsetTop + 'px');
    c.style.setProperty('--pw', a.offsetWidth + 'px'); c.style.setProperty('--ph', a.offsetHeight + 'px'); c.style.setProperty('--po', '1');
    if (first && !reduce) requestAnimationFrame(function () { requestAnimationFrame(function () { c.setAttribute('data-sy-pill', 'ready'); }); });
  }
  var queued = false;
  function sweep() { queued = false; document.querySelectorAll(PILL).forEach(place); }
  function queue() { if (!queued) { queued = true; requestAnimationFrame(sweep); } }
  new MutationObserver(queue).observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'] });
  window.addEventListener('resize', queue);
  queue();
})();
