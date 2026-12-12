// Céu discreto (estrelas esparsas que cintilam) e esfera de poeira da tela de início, em canvas 2D na densidade real.
(function () {
  'use strict';
  var reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
  function prng(seed) { return function () { seed = (seed * 16807) % 2147483647; return seed / 2147483647; }; }

  // ---- céu: pontos fixos e cintilação lenta ----
  window.OrionCeu = function (canvas) {
    var ctx = canvas.getContext('2d'), rnd = prng(11), stars = [], W = 0, H = 0, dpr = 1;
    for (var i = 0; i < 170; i++) stars.push({ x: rnd(), y: rnd(), r: 0.3 + rnd() * rnd() * 1.1, a: 0.1 + rnd() * 0.4, ph: rnd() * 6.28, sp: 0.2 + rnd() * 0.5, c: rnd() < 0.18 ? '255,226,200' : rnd() < 0.3 ? '190,208,255' : '226,232,244' });
    function size() {
      dpr = window.devicePixelRatio || 1; W = canvas.clientWidth; H = canvas.clientHeight;
      canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
    }
    function frame(t) {
      if (!canvas.isConnected) return;
      if (canvas.width !== Math.round(canvas.clientWidth * dpr)) size();
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
      for (var i = 0; i < stars.length; i++) {
        var s = stars[i], a = s.a * (reduce ? 0.8 : 0.65 + 0.35 * Math.sin(t / 1000 * s.sp + s.ph));
        ctx.fillStyle = 'rgba(' + s.c + ',' + a.toFixed(3) + ')';
        ctx.beginPath(); ctx.arc(s.x * W, s.y * H, s.r, 0, 6.2832); ctx.fill();
      }
      if (!reduce) requestAnimationFrame(frame);
    }
    size(); requestAnimationFrame(frame);
  };

  // ---- esfera: ~1500 pontos num reticulado de Fibonacci, giro lento, respiração e halo azul tênue ----
  window.OrionEsfera = function (canvas) {
    var ctx = canvas.getContext('2d'), N = 1500, pts = [], dpr = window.devicePixelRatio || 1, W = canvas.clientWidth, H = canvas.clientHeight;
    canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
    var g = Math.PI * (3 - Math.sqrt(5));
    for (var i = 0; i < N; i++) {
      var y = 1 - 2 * (i + 0.5) / N, r = Math.sqrt(1 - y * y), th = g * i;
      pts.push({ x: Math.cos(th) * r, y: y, z: Math.sin(th) * r, ph: (i * 0.618) % 1 * 6.28 });
    }
    function frame(t) {
      if (!canvas.isConnected) return;
      var s = t / 1000, R = Math.min(W, H) * 0.42 * (1 + (reduce ? 0 : 0.018 * Math.sin(s * 0.9)));
      var cx = W / 2, cy = H / 2, rot = reduce ? 0.6 : s * 0.09, cr = Math.cos(rot), sr = Math.sin(rot), tilt = 0.32, ct = Math.cos(tilt), st = Math.sin(tilt);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
      var halo = ctx.createRadialGradient(cx, cy, R * 0.2, cx, cy, Math.min(cx, cy, R * 1.9)); // some antes da borda do canvas: sem retângulo em volta da esfera
      halo.addColorStop(0, 'rgba(120,150,230,.10)'); halo.addColorStop(0.55, 'rgba(90,120,210,.035)'); halo.addColorStop(1, 'rgba(60,90,190,0)');
      ctx.fillStyle = halo; ctx.fillRect(0, 0, W, H);
      var body = ctx.createRadialGradient(cx - R * 0.3, cy - R * 0.35, R * 0.1, cx, cy, R);
      body.addColorStop(0, 'rgba(34,40,62,.55)'); body.addColorStop(1, 'rgba(8,10,18,.8)');
      ctx.fillStyle = body; ctx.beginPath(); ctx.arc(cx, cy, R * 0.985, 0, 6.2832); ctx.fill();
      for (var layer = 0; layer < 2; layer++) {
        ctx.fillStyle = layer ? 'rgba(236,241,255,.8)' : 'rgba(150,170,225,.38)';
        ctx.beginPath();
        for (var i = 0; i < N; i++) {
          var p = pts[i];
          var x1 = p.x * cr + p.z * sr, z1 = -p.x * sr + p.z * cr;
          var y2 = p.y * ct - z1 * st, z2 = p.y * st + z1 * ct;
          var front = z2 > 0; if (layer === 1 && !front) continue; if (layer === 0 && front) continue;
          var dep = (z2 + 1) / 2, rr = layer ? 0.45 + dep * 0.75 : 0.35;
          var tw = reduce ? 1 : 0.85 + 0.15 * Math.sin(s * 1.3 + p.ph);
          var px = cx + x1 * R, py = cy + y2 * R;
          ctx.moveTo(px + rr * tw, py); ctx.arc(px, py, rr * tw, 0, 6.2832);
        }
        ctx.fill();
      }
      if (!reduce) requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  };
})();
