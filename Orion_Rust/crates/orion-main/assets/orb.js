// Orbe do início: nuvem de pontos numa esfera que gira devagar e respira, em canvas 2D na densidade real.
(function () {
  'use strict';
  var N = 1100, pts = [], t0 = 0, canvas, ctx, dpr = 1, W = 0, H = 0, raf = 0;
  var reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
  var seed = 11;
  function rnd() { seed = (seed * 16807) % 2147483647; return seed / 2147483647; }
  for (var i = 0; i < N; i++) {
    var y = 1 - (i / (N - 1)) * 2, r = Math.sqrt(1 - y * y), th = i * 2.399963229728653;
    pts.push({ x: Math.cos(th) * r, y: y, z: Math.sin(th) * r, a: 0.35 + rnd() * 0.65, s: 0.5 + rnd() * 0.9, ph: rnd() * 6.28 });
  }
  function fit() {
    var b = canvas.getBoundingClientRect();
    dpr = window.devicePixelRatio || 1; W = b.width; H = b.height;
    canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
  }
  function draw(ts) {
    var t = (ts || 0) / 1000;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    var cx = W / 2, cy = H / 2, R = Math.min(W, H) * 0.36 * (1 + 0.025 * Math.sin(t * 0.9));
    var g = ctx.createRadialGradient(cx, cy, R * 0.1, cx, cy, R * 1.7);
    g.addColorStop(0, 'rgba(74,140,153,.20)'); g.addColorStop(0.55, 'rgba(74,140,153,.05)'); g.addColorStop(1, 'rgba(74,140,153,0)');
    ctx.fillStyle = g; ctx.fillRect(0, 0, W, H);
    var ay = reduce ? 0.6 : t * 0.16, ax = 0.35, cyaw = Math.cos(ay), syaw = Math.sin(ay), cp = Math.cos(ax), sp = Math.sin(ax);
    for (var i = 0; i < N; i++) {
      var p = pts[i];
      var x = p.x * cyaw + p.z * syaw, z = -p.x * syaw + p.z * cyaw, y = p.y * cp - z * sp; z = p.y * sp + z * cp;
      var k = 1 / (1.9 - z * 0.55), sx = cx + x * R * k * 1.45, sy = cy + y * R * k * 1.45;
      var depth = (z + 1) / 2, tw = reduce ? 1 : 0.8 + 0.2 * Math.sin(t * p.s + p.ph);
      var a = (0.08 + depth * 0.7) * p.a * tw, rr = (0.45 + depth * 1.05) * p.s;
      ctx.fillStyle = 'rgba(' + (150 + depth * 80 | 0) + ',' + (190 + depth * 50 | 0) + ',' + (225 + depth * 25 | 0) + ',' + a.toFixed(3) + ')';
      ctx.beginPath(); ctx.arc(sx, sy, rr, 0, 6.2832); ctx.fill();
    }
  }
  function frame(ts) { raf = 0; if (!canvas || !canvas.isConnected) return; draw(ts); if (!reduce && !document.hidden) raf = requestAnimationFrame(frame); }
  function mount(el) { canvas = el; ctx = canvas.getContext('2d'); fit(); draw(0); if (!reduce) raf = requestAnimationFrame(frame); }
  window.addEventListener('resize', function () { if (canvas && canvas.isConnected) fit(); });
  document.addEventListener('visibilitychange', function () { if (!document.hidden && !raf && canvas && canvas.isConnected && !reduce) raf = requestAnimationFrame(frame); });
  // O Dioxus monta e desmonta o canvas conforme a tela: acompanha o elemento atual.
  setInterval(function () {
    var el = document.getElementById('orb');
    if (el && el !== canvas) mount(el);
    else if (el && !raf && !reduce && !document.hidden) raf = requestAnimationFrame(frame);
  }, 150);
})();
