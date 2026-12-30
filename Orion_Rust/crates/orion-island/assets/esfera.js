// Esfera de pontinhos do modo ao vivo (F28.14): a mesma da página Início (orion-inicio/assets/ceu.js), em
// miniatura para a ilha e a bolinha avulsa. Pontos num reticulado de Fibonacci, giro lento, respiração e halo.
// Liga sozinha em todo `canvas.isl-esfera` que aparecer e lê o estado do próprio canvas a cada quadro:
// `data-st` (ouvindo, pensando, agindo, esperando, falando, pausado) e `data-lv` (volume da voz, 0 a 1).
(function () {
  'use strict';
  var reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
  // cor, energia e giro por fase; a voz soma energia por cima do "ouvindo" e do "falando"
  var FASES = {
    ouvindo:   { c: [92, 196, 214],  e: 0.3,  g: 1 },
    pensando:  { c: [132, 150, 255], e: 0.6,  g: 3.2 },
    agindo:    { c: [244, 246, 250], e: 0.75, g: 2 },
    esperando: { c: [244, 246, 250], e: 0.5,  g: 0.6, pulso: true },
    falando:   { c: [112, 214, 168], e: 0.7,  g: 1.4 },
    pausado:   { c: [120, 124, 134], e: 0,    g: 0, apagada: true }
  };
  var PADRAO = { c: [132, 150, 230], e: 0.2, g: 1 };
  // Com a ilha ou a bolinha escondida (orion-ui/assets/pausa.js), o quadro fica guardado até ela voltar.
  function pede(f) { if (window.OrionPausa) OrionPausa.quadro(f); else requestAnimationFrame(f); }

  function liga(canvas) {
    if (canvas.dataset.on) return;
    canvas.dataset.on = '1';
    var ctx = canvas.getContext('2d'), N = 160, pts = [], g = Math.PI * (3 - Math.sqrt(5));
    for (var i = 0; i < N; i++) {
      var y = 1 - 2 * (i + 0.5) / N, r = Math.sqrt(1 - y * y), th = g * i;
      pts.push({ x: Math.cos(th) * r, y: y, z: Math.sin(th) * r, ph: (i * 0.618) % 1 * 6.28 });
    }
    var W = 0, H = 0, dpr = 1, energy = 0, tone = PADRAO.c.slice(), luz = 1, rot = 0.6, last = 0;
    // desenha com o dobro (ou mais) de pixels e deixa o navegador reduzir: na miniatura, sem serrilhado
    function size() {
      dpr = Math.max(2, Math.ceil((window.devicePixelRatio || 1) * 2)); W = canvas.clientWidth; H = canvas.clientHeight;
      canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
    }
    function frame(t) {
      if (!canvas.isConnected) return;
      if (!canvas.clientWidth) { last = 0; setTimeout(function () { pede(frame); }, 500); return; } // fora da tela
      if (!W || canvas.width !== Math.round(canvas.clientWidth * dpr)) size();
      var dt = last ? Math.min(0.05, (t - last) / 1000) : 0.016; last = t;
      var s = t / 1000, f = FASES[canvas.dataset.st] || PADRAO, lv = Math.max(0, Math.min(1, parseFloat(canvas.dataset.lv) || 0));
      var alvo = Math.min(1, f.e + (f.apagada ? 0 : lv * 0.8));
      if (f.pulso && !reduce) alvo += 0.25 * (0.5 + 0.5 * Math.sin(s * 5));
      var k = 1 - Math.exp(-dt * 6);
      energy += (alvo - energy) * k;
      luz += ((f.apagada ? 0.45 : 1) - luz) * k;
      for (var c = 0; c < 3; c++) tone[c] += (f.c[c] - tone[c]) * k;
      var tr = Math.round(tone[0]) + ',' + Math.round(tone[1]) + ',' + Math.round(tone[2]);
      var breath = 0.02 + energy * 0.04, R = Math.min(W, H) * 0.42 * (1 + 0.08 * energy + (reduce ? 0 : breath * Math.sin(s * (0.9 + energy * 2.4))));
      if (!reduce) rot += dt * (0.12 + energy * 0.6) * f.g;
      var cx = W / 2, cy = H / 2, cr = Math.cos(rot), sr = Math.sin(rot), ct = Math.cos(0.32), st = Math.sin(0.32);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
      var halo = ctx.createRadialGradient(cx, cy, R * 0.2, cx, cy, Math.min(cx, cy));
      halo.addColorStop(0, 'rgba(' + tr + ',' + ((0.14 + energy * 0.28) * luz).toFixed(3) + ')'); halo.addColorStop(1, 'rgba(' + tr + ',0)');
      ctx.fillStyle = halo; ctx.fillRect(0, 0, W, H);
      var body = ctx.createRadialGradient(cx - R * 0.3, cy - R * 0.35, R * 0.1, cx, cy, R);
      body.addColorStop(0, 'rgba(34,40,62,.7)'); body.addColorStop(1, 'rgba(8,10,18,.9)');
      ctx.fillStyle = body; ctx.beginPath(); ctx.arc(cx, cy, R * 0.985, 0, 6.2832); ctx.fill();
      for (var layer = 0; layer < 2; layer++) {
        // os pontos da frente levam a cor da fase misturada ao branco; os de trás, a cor pura e mais fraca
        var fr = Math.round(tone[0] * 0.55 + 255 * 0.45) + ',' + Math.round(tone[1] * 0.55 + 255 * 0.45) + ',' + Math.round(tone[2] * 0.55 + 255 * 0.45);
        ctx.fillStyle = layer ? 'rgba(' + fr + ',' + ((0.88 + energy * 0.12) * luz).toFixed(3) + ')' : 'rgba(' + tr + ',' + ((0.5 + energy * 0.2) * luz).toFixed(3) + ')';
        ctx.beginPath();
        for (var i = 0; i < N; i++) {
          var p = pts[i], x1 = p.x * cr + p.z * sr, z1 = -p.x * sr + p.z * cr;
          var y2 = p.y * ct - z1 * st, z2 = p.y * st + z1 * ct, front = z2 > 0;
          if ((layer === 1) !== front) continue;
          // pontos em pixel de tela: na miniatura, menos de meio pixel some
          var dep = (z2 + 1) / 2, rr = (layer ? 0.4 + dep * 0.55 : 0.3) * (W < 60 ? 1 : 1.6);
          var wave = energy > 0.02 ? 1 + energy * 0.07 * Math.sin(s * 4.2 - p.y * 4.5) : 1;
          var tw = reduce ? 1 : 0.85 + 0.15 * Math.sin(s * 1.3 + p.ph);
          var px = cx + x1 * R * wave, py = cy + y2 * R * wave;
          ctx.moveTo(px + rr * tw, py); ctx.arc(px, py, rr * tw, 0, 6.2832);
        }
        ctx.fill();
      }
      if (reduce) { setTimeout(function () { pede(frame); }, 500); return; }
      // calma, 24 quadros bastam; com voz ou agindo, 60. Sem foco da janela, no máximo 24.
      var fps = energy > 0.45 || lv > 0.05 ? 60 : 24;
      if (fps >= 60 && document.hasFocus()) pede(frame);
      else setTimeout(function () { pede(frame); }, 1000 / 24);
    }
    size(); pede(frame);
  }

  function procura(raiz) {
    if (raiz.querySelectorAll) raiz.querySelectorAll('canvas.isl-esfera').forEach(liga);
  }
  function comeca() {
    procura(document);
    new MutationObserver(function (ms) {
      for (var i = 0; i < ms.length; i++) for (var j = 0; j < ms[i].addedNodes.length; j++) {
        var n = ms[i].addedNodes[j];
        if (n.nodeType !== 1) continue;
        if (n.matches && n.matches('canvas.isl-esfera')) liga(n); else procura(n);
      }
    }).observe(document.documentElement, { childList: true, subtree: true });
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', comeca); else comeca();
})();
