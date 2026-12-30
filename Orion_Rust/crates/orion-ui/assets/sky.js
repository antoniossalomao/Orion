// Constelação de Orion do instalador, desenhada em canvas 2D na densidade real da tela.
// Mesma simulação do orion-sky (PRNG Park–Miller seed 7, câmera com respiração, linhas que crescem),
// mas com coordenadas em pixels CSS e o canvas em `devicePixelRatio`: nada é esticado nem pixelado.
(function () {
  'use strict';
  var W = 468, H = 559;
  var seed = 7;
  function rnd() { seed = (seed * 16807) % 2147483647; return seed / 2147483647; }
  function clamp(v, a, b) { return v < a ? a : v > b ? b : v; }
  function easeIO(p) { p = clamp(p, 0, 1); return p < 0.5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2; }

  var KIND = { warm: [240, 190, 120], cool: [176, 192, 236], white: [232, 236, 248], neb1: [110, 96, 180], neb2: [214, 128, 140] };

  var bg = [], dust = [];
  for (var i = 0; i < 260; i++) {
    var z = rnd(), x = rnd(), y = rnd();
    var ph = rnd() * Math.PI * 2, sp = 0.15 + rnd() * 0.35;
    var tint = rnd() < 0.15 ? [255, 220, 190] : (rnd() < 0.25 ? [190, 205, 255] : [225, 230, 242]);
    bg.push({ x: x, y: y, z: z, r: 0.25 + z * z * 1.1, a: 0.08 + z * 0.4, ph: ph, sp: sp, tint: tint });
  }
  for (var j = 0; j < 90; j++) {
    var t = rnd();
    var yy = 0.15 + t * 0.75 + (rnd() - 0.5) * 0.18;
    var r = 20 + rnd() * 50;
    dust.push({ x: t, y: yy, r: r, a: 0.012 + rnd() * 0.02 });
  }

  function star(name, x, y, r, kind, core, step, delay) {
    return { name: name, x: x, y: y, r: r, kind: kind, core: core, step: step, delay: delay, a: 0, born: -1 };
  }
  var stars = [
    star('Betelgeuse', 0.30, 0.22, 3.2, 'warm', [0xff, 0xd9, 0xa0], 0, 0),
    star('Bellatrix', 0.66, 0.26, 2.2, 'cool', [0xe6, 0xec, 0xff], 1, 0),
    star('Alnitak', 0.40, 0.52, 2.4, 'white', [0xf2, 0xf4, 0xff], 2, 0),
    star('Alnilam', 0.475, 0.50, 2.6, 'white', [0xf2, 0xf4, 0xff], 2, 0.35),
    star('Mintaka', 0.55, 0.48, 2.3, 'white', [0xf2, 0xf4, 0xff], 2, 0.70),
    star('Saiph', 0.64, 0.80, 2.2, 'cool', [0xe6, 0xec, 0xff], 3, 0),
    star('Rigel', 0.28, 0.78, 3.4, 'cool', [0xee, 0xf2, 0xff], 4, 0)
  ];
  // A constelação aparece inteira desde a primeira tela, estrela por estrela, em cascata rápida.
  [0, 1.1, 0.5, 0.8, 1.4, 1.7, 2.0].forEach(function (d, i) { stars[i].born = d * 0.8; });
  var lines = [[0, 2], [2, 3], [3, 4], [1, 4], [0, 1], [4, 5], [2, 6]].map(function (p) { return { a: p[0], b: p[1], p: 0 }; });

  var S = { lit: 5, done: 0, sec: 0, px: 0, py: 0, tx: 0, ty: 0, shoot: null, nextShoot: 5 };
  var canvas, ctx, dpr = 1, backdrop = null, last = 0, raf = 0, reduce = false, running = true;

  function rgba(c, a) { return 'rgba(' + c[0] + ',' + c[1] + ',' + c[2] + ',' + a + ')'; }

  // Gradiente radial com a curva de alpha dos sprites do protótipo.
  function glow(g, cx, cy, diameter, c, alpha) {
    if (diameter <= 0.5 || alpha <= 0.002) return;
    var rad = diameter / 2;
    var gr = g.createRadialGradient(cx, cy, 0, cx, cy, rad);
    gr.addColorStop(0, rgba(c, alpha));
    gr.addColorStop(0.08, rgba(c, alpha * 0.75));
    gr.addColorStop(0.25, rgba(c, alpha * 0.22));
    gr.addColorStop(0.55, rgba(c, alpha * 0.05));
    gr.addColorStop(1, rgba(c, 0));
    g.fillStyle = gr;
    g.fillRect(cx - rad, cy - rad, diameter, diameter);
  }

  function buildBackdrop() {
    var c = document.createElement('canvas');
    c.width = Math.round(W * dpr); c.height = Math.round(H * dpr);
    var g = c.getContext('2d');
    g.scale(dpr, dpr);
    g.fillStyle = '#07080b'; g.fillRect(0, 0, W, H);
    var vmax = Math.max(W, H) * 0.8;
    var vg = g.createRadialGradient(W * 0.45, H * 0.45, 0, W * 0.45, H * 0.45, vmax);
    vg.addColorStop(0, 'rgba(16,19,30,0.5)'); vg.addColorStop(1, 'rgba(22,26,40,0)');
    g.fillStyle = vg; g.fillRect(0, 0, W, H);
    g.globalCompositeOperation = 'lighter';
    dust.forEach(function (d) { glow(g, d.x * W, d.y * H, d.r * 4, KIND.cool, d.a * 0.3); });
    var nx = 0.5 * W, ny = 0.64 * H, m = Math.min(W, H), nb = 0.14;
    glow(g, nx, ny, m * 0.75, KIND.neb1, 0.20 * nb);
    glow(g, nx + 10, ny + 8, m * 0.38, KIND.neb2, 0.18 * nb);
    glow(g, nx + 4, ny + 4, m * 0.10, KIND.white, 0.10 * nb);
    backdrop = c;
  }

  function fit() {
    var d = Math.min(4, Math.max(2, (window.devicePixelRatio || 1) * 1.5));
    if (backdrop && d === dpr && canvas.width === Math.round(W * dpr)) return;
    dpr = d;
    canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
    canvas.style.width = W + 'px'; canvas.style.height = H + 'px';
    buildBackdrop();
  }

  function cam() {
    return {
      cx: W * 0.47, cy: H * 0.5,
      zoom: 1.1 + 0.012 * Math.sin(S.sec * 0.11) + 0.03 * S.done,
      rot: 0.012 * Math.sin(S.sec * 0.05),
      ox: Math.sin(S.sec * 0.07) * 5 - S.px * 6,
      oy: Math.cos(S.sec * 0.09) * 4 - S.py * 6
    };
  }
  function project(c, x, y, z) {
    var dx = (x * W - c.cx) * c.zoom, dy = (y * H - c.cy) * c.zoom;
    var a = c.rot * z, co = Math.cos(a), si = Math.sin(a);
    return [c.cx + dx * co - dy * si + c.ox * z, c.cy + dx * si + dy * co + c.oy * z];
  }

  function step(dtRaw) {
    var dt = clamp(dtRaw, 0, 0.05);
    S.sec += dt;
    S.px += (S.tx - S.px) * Math.min(dt * 3, 1);
    S.py += (S.ty - S.py) * Math.min(dt * 3, 1);
    stars.forEach(function (s) {
      var on = s.step < S.lit;
      if (on && s.born < 0) s.born = S.sec + s.delay;
      if (!on) s.born = -1;
      var active = on && S.sec >= s.born;
      s.a += ((active ? 1 : 0) - s.a) * (1 - Math.exp(-(active ? 1.6 : 4) * dt));
    });
    lines.forEach(function (l) {
      var ready = stars[l.a].a > 0.85 && stars[l.b].a > 0.85;
      l.p = ready ? Math.min(l.p + dt / 1.6, 1) : Math.max(l.p - dt * 2, 0);
    });
    var target = S.lit >= 6 && stars[6].a > 0.9 ? 1 : 0;
    S.done += (target - S.done) * (1 - Math.exp(-0.8 * dt));
    if (!S.shoot && S.sec > S.nextShoot) {
      S.shoot = { x: 0.35 + rnd() * 0.55, y: 0.04 + rnd() * 0.25, born: S.sec };
      S.nextShoot = S.sec + 9 + rnd() * 9;
    }
    if (S.shoot && (S.sec - S.shoot.born) / 1.3 >= 1) S.shoot = null;
  }

  function line(g, x1, y1, x2, y2, w, c1, c2, a1, a2) {
    var gr = g.createLinearGradient(x1, y1, x2, y2);
    gr.addColorStop(0, rgba(c1, a1)); gr.addColorStop(1, rgba(c2, a2));
    g.strokeStyle = gr; g.lineWidth = w; g.lineCap = 'round';
    g.beginPath(); g.moveTo(x1, y1); g.lineTo(x2, y2); g.stroke();
  }

  function draw() {
    var g = ctx;
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.globalCompositeOperation = 'source-over';
    g.drawImage(backdrop, 0, 0);
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    var c = cam();

    // estrelas de fundo
    bg.forEach(function (s) {
      var p = project(c, s.x, s.y, 0.3 + s.z * 0.7);
      var tw = 0.75 + 0.25 * Math.sin(S.sec * s.sp * 3 + s.ph);
      g.globalCompositeOperation = 'source-over';
      g.fillStyle = rgba(s.tint, s.a * tw);
      g.beginPath(); g.arc(p[0], p[1], Math.max(s.r, 0.35), 0, 6.2832); g.fill();
      if (s.z > 0.85) { g.globalCompositeOperation = 'lighter'; glow(g, p[0], p[1], s.r * 14, KIND.white, 0.10 * tw); }
    });

    var pos = stars.map(function (s) { return project(c, s.x, s.y, 1); });
    g.globalCompositeOperation = 'lighter';
    lines.forEach(function (l) {
      var a = pos[l.a], b = pos[l.b];
      g.globalCompositeOperation = 'source-over';
      line(g, a[0], a[1], b[0], b[1], 1, [138, 144, 168], [138, 144, 168], 0.1, 0.1);
      if (l.p <= 0.001) return;
      var e = easeIO(l.p), xe = a[0] + (b[0] - a[0]) * e, ye = a[1] + (b[1] - a[1]) * e;
      g.globalCompositeOperation = 'lighter';
      line(g, a[0], a[1], xe, ye, 2.2, [190, 204, 240], [210, 220, 245], 0.02, 0.10);
      line(g, a[0], a[1], xe, ye, 0.8, [200, 210, 235], [225, 232, 248], 0.30, 0.42);
      if (l.p < 0.999) glow(g, xe, ye, 28, KIND.white, 0.7 * (1 - l.p * 0.6));
    });

    var ang = S.sec * 0.03, sa = Math.sin(ang), ca = Math.cos(ang);
    stars.forEach(function (s, i) {
      var p = pos[i], tw = 1 + 0.06 * Math.sin(S.sec * 1.3 + s.x * 20);
      if (s.a < 0.99) {
        g.globalCompositeOperation = 'source-over';
        g.fillStyle = 'rgba(138,144,168,' + (0.25 * (1 - s.a)) + ')';
        g.beginPath(); g.arc(p[0], p[1], s.r * 0.6, 0, 6.2832); g.fill();
      }
      if (s.a < 0.01) return;
      var age = s.born < 0 ? 99 : Math.max(S.sec - s.born, 0);
      var birth = age < 2.4 ? Math.sin(Math.min(age / 2.4, 1) * Math.PI) : 0;
      g.globalCompositeOperation = 'lighter';
      glow(g, p[0], p[1], s.r * (14 + 12 * birth + 4 * S.done) * tw, KIND[s.kind], s.a * (0.38 + 0.3 * birth));
      glow(g, p[0], p[1], s.r * 4 * tw, KIND.white, s.a * 0.6);
      var len = s.r * (5 + 4 * birth) * tw, pa = s.a * (0.06 + 0.2 * birth);
      line(g, p[0], p[1], p[0] + ca * len, p[1] + sa * len, 0.9, s.core, s.core, pa, 0);
      line(g, p[0], p[1], p[0] - ca * len, p[1] - sa * len, 0.9, s.core, s.core, pa, 0);
      line(g, p[0], p[1], p[0] - sa * len * 0.8, p[1] + ca * len * 0.8, 0.9, s.core, s.core, pa, 0);
      line(g, p[0], p[1], p[0] + sa * len * 0.8, p[1] - ca * len * 0.8, 0.9, s.core, s.core, pa, 0);
      g.globalCompositeOperation = 'source-over';
      g.fillStyle = rgba(s.core, s.a);
      g.beginPath(); g.arc(p[0], p[1], s.r * 0.75, 0, 6.2832); g.fill();
    });

    if (S.shoot) {
      var f = (S.sec - S.shoot.born) / 1.3;
      if (f >= 0 && f < 1) {
        var e2 = 1 - (1 - f) * (1 - f), sx = (S.shoot.x - e2 * 0.3) * W, sy = (S.shoot.y + e2 * 0.2) * H, sal = Math.sin(f * Math.PI);
        g.globalCompositeOperation = 'lighter';
        line(g, sx, sy, sx + 90, sy - 60, 1.2, [240, 242, 250], [240, 242, 250], 0.8 * sal, 0);
        glow(g, sx, sy, 14, KIND.white, sal * 0.8);
      }
    }
    g.globalCompositeOperation = 'source-over';
  }

  function frame(now) {
    raf = 0;
    if (!running) return;
    // A tela com a constelação saiu (entrou no app): para de desenhar e só confere se ela voltou.
    if (!canvas.isConnected) {
      var el = document.getElementById('sky');
      if (el) { canvas = el; ctx = canvas.getContext('2d'); backdrop = null; }
      else { raf = 1; last = 0; setTimeout(function () { frame(performance.now()); }, 300); return; }
    }
    var dt = last ? (now - last) / 1000 : 1 / 60;
    last = now;
    fit();
    step(reduce ? Math.min(dt, 0.016) * 0.35 : dt);
    draw();
    raf = 1; // marcado: `start` não abre um segundo laço enquanto o próximo quadro espera
    // O balanço da câmera e a cintilação são lentos: 30 quadros por segundo bastam (20 sem o foco da janela).
    // O ritmo da tela fica para estrela nascendo, linha crescendo, meteoro e mouse.
    if (moving()) { pede(frame); return; }
    var p = document.hasFocus() ? 1000 / 30 : 50, wait = p - (performance.now() + 10) % p;
    if (wait < p / 3) wait += p;
    setTimeout(function () { pede(frame); }, wait);
  }
  // Com a janela escondida ou minimizada (pausa.js), o quadro fica guardado até ela voltar.
  function pede(f) { if (window.OrionPausa) OrionPausa.quadro(f); else requestAnimationFrame(f); }
  function moving() {
    if (S.shoot || Math.abs(S.tx - S.px) + Math.abs(S.ty - S.py) > 0.004) return true;
    if (stars.some(function (s) { return s.step < S.lit && s.a < 0.99; })) return true;
    return lines.some(function (l) { return l.p > 0 && l.p < 1; });
  }
  function start() { if (!raf && running) { last = 0; raf = requestAnimationFrame(frame); } }

  window.orionSky = {
    setLit: function (n) { S.lit = Math.max(S.lit, Math.min(n, 6)); },
    // Posição estática para capturas de tela: avança a simulação sem desenhar cada quadro.
    warm: function (seconds) { for (var t = 0; t < seconds; t += 1 / 30) step(1 / 30); draw(); }
  };

  function init() {
    canvas = document.getElementById('sky');
    if (!canvas) return;
    ctx = canvas.getContext('2d');
    reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
    fit();
    document.addEventListener('mousemove', function (e) {
      S.tx = clamp(e.clientX / 960 - 0.5, -0.5, 0.5); S.ty = clamp(e.clientY / 600 - 0.5, -0.5, 0.5);
    });
    document.addEventListener('visibilitychange', function () { running = !document.hidden; if (running) start(); });
    step(0.016); draw(); start();
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init); else init();
  // O Dioxus monta o canvas depois do carregamento: tenta de novo até existir.
  var tries = 0, iv = setInterval(function () {
    if (canvas && canvas.isConnected) { if (++tries > 3) clearInterval(iv); return; }
    var el = document.getElementById('sky');
    if (el) { canvas = el; ctx = canvas.getContext('2d'); backdrop = null; fit(); start(); }
  }, 100);
})();
