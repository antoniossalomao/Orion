// Céu discreto (estrelas esparsas que cintilam) e esfera de poeira da tela de início, em canvas 2D na densidade real.
(function () {
  'use strict';
  var reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Ritmo dos quadros: parado, o desenho não acompanha a tela (60 a 144 vezes por segundo, com o vidro fosco dos
  // painéis refeito a cada uma); `fps` 60 ou mais só durante um movimento rápido. Sem o foco da janela, 20 bastam.
  // Os quadros caem numa grade comum de tempo, para o céu e a esfera saírem juntos em vez de se intercalarem.
  // Na bateria (efeitos automáticos, F17.04) os dois seguem vivos, mas a 5 quadros por segundo.
  // Com a janela escondida ou minimizada (orion-ui/assets/pausa.js), o quadro fica guardado até ela voltar.
  function pede(f) { if (window.OrionPausa) OrionPausa.quadro(f); else requestAnimationFrame(f); }
  function proximo(f, fps) {
    if (window.OrionEfeitos && OrionEfeitos.economia()) fps = 5;
    else if (!document.hasFocus()) fps = Math.min(fps, 20);
    if (fps >= 60) { pede(f); return; }
    var p = 1000 / fps, espera = p - (performance.now() + 10) % p;
    if (espera < p / 3) espera += p; // o quadro saiu um pouco antes da marca: espera a seguinte
    setTimeout(function () { pede(f); }, espera);
  }
  function prng(seed) { return function () { seed = (seed * 16807) % 2147483647; return seed / 2147483647; }; }

  // ---- céu: pontos fixos e cintilação lenta ----
  window.OrionCeu = function (canvas) {
    var ctx = canvas.getContext('2d'), rnd = prng(11), stars = [], W = 0, H = 0, dpr = 1;
    for (var i = 0; i < 170; i++) stars.push({ x: rnd(), y: rnd(), r: 0.3 + rnd() * rnd() * 1.1, a: 0.1 + rnd() * 0.4, ph: rnd() * 6.28, sp: 0.2 + rnd() * 0.5, c: rnd() < 0.18 ? '255,226,200' : rnd() < 0.3 ? '190,208,255' : '226,232,244' });
    function size() {
      dpr = window.devicePixelRatio || 1; W = canvas.clientWidth; H = canvas.clientHeight;
      canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
    }
    // meteoros (Stackyard: meteoros): um risco de luz cruza o céu na diagonal de tempos em tempos
    var met = null, nextMet = 2500 + rnd() * 4000;
    function frame(t) {
      if (!canvas.isConnected) return;
      if (!canvas.clientWidth) { proximo(frame, 2); return; } // fora da tela (escondido pelo CSS): só confere a volta
      if (canvas.width !== Math.round(canvas.clientWidth * dpr)) size();
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
      for (var i = 0; i < stars.length; i++) {
        var s = stars[i], a = s.a * (reduce ? 0.8 : 0.65 + 0.35 * Math.sin(t / 1000 * s.sp + s.ph));
        ctx.fillStyle = 'rgba(' + s.c + ',' + a.toFixed(3) + ')';
        ctx.beginPath(); ctx.arc(s.x * W, s.y * H, s.r, 0, 6.2832); ctx.fill();
      }
      if (!reduce) {
        if (!met && t > nextMet) met = { t0: t, x: (0.25 + Math.random() * 0.7) * W, y: Math.random() * H * 0.35, len: 90 + Math.random() * 90, dur: 900 + Math.random() * 600 };
        if (met) {
          var p = (t - met.t0) / met.dur;
          if (p >= 1) { met = null; nextMet = t + 5000 + Math.random() * 9000; }
          else {
            var ang = 2.45, dist = p * Math.min(W, H) * 0.55, hx = met.x + Math.cos(ang) * dist, hy = met.y + Math.sin(ang) * dist;
            var tx = hx - Math.cos(ang) * met.len, ty = hy - Math.sin(ang) * met.len, fade = Math.sin(Math.PI * p);
            var g = ctx.createLinearGradient(hx, hy, tx, ty);
            g.addColorStop(0, 'rgba(236,241,255,' + (0.75 * fade).toFixed(3) + ')'); g.addColorStop(1, 'rgba(160,190,230,0)');
            ctx.strokeStyle = g; ctx.lineWidth = 1.1; ctx.beginPath(); ctx.moveTo(hx, hy); ctx.lineTo(tx, ty); ctx.stroke();
            ctx.fillStyle = 'rgba(255,255,255,' + (0.9 * fade).toFixed(3) + ')'; ctx.beginPath(); ctx.arc(hx, hy, 1.1, 0, 6.2832); ctx.fill();
          }
        }
      }
      if (!reduce) proximo(frame, met ? 60 : 15); // a cintilação leva de 9 a 30 s: 15 quadros não se notam
    }
    size(); pede(frame);
  };

  // ---- esfera: ~1500 pontos num reticulado de Fibonacci, giro lento, respiração e halo azul tênue ----
  // Reage ao que acontece em volta: inclina na direção do mouse, gira mais rápido com o mouse em cima
  // ou com o composer em foco, e ganha energia e cor com a voz ao vivo (gravando, pensando, falando).
  window.OrionEsfera = function (canvas) {
    var ctx = canvas.getContext('2d'), N = 1500, pts = [], dpr = window.devicePixelRatio || 1, W = canvas.clientWidth, H = canvas.clientHeight;
    canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr);
    var g = Math.PI * (3 - Math.sqrt(5));
    for (var i = 0; i < N; i++) {
      var y = 1 - 2 * (i + 0.5) / N, r = Math.sqrt(1 - y * y), th = g * i;
      pts.push({ x: Math.cos(th) * r, y: y, z: Math.sin(th) * r, ph: (i * 0.618) % 1 * 6.28 });
    }
    // estado que a esfera persegue com suavidade: inclinação pelo mouse, energia e tom (azul, acento, verde)
    var mx = 0, my = 0, tx = 0, ty = 0, hover = false, energy = 0, tone = [120, 150, 230], toneT = tone.slice(), rot = 0.6, last = 0, voiceAt = 0, voice = '';
    function onMove(e) {
      var b = canvas.getBoundingClientRect(); if (!b.width) return;
      var cx = b.left + b.width / 2, cy = b.top + b.height / 2;
      mx = Math.max(-1, Math.min(1, (e.clientX - cx) / (window.innerWidth / 2)));
      my = Math.max(-1, Math.min(1, (e.clientY - cy) / (window.innerHeight / 2)));
      hover = Math.hypot(e.clientX - cx, e.clientY - cy) < Math.min(b.width, b.height) * 0.45;
    }
    window.addEventListener('mousemove', onMove, { passive: true });
    function readVoice(now) {
      if (now - voiceAt < 250) return; voiceAt = now;
      var v = document.querySelector('.ivoz');
      voice = !v ? '' : v.classList.contains('recording') ? 'rec' : v.classList.contains('speaking') ? 'talk' : (v.classList.contains('thinking') || v.classList.contains('transcribing')) ? 'think' : 'on';
    }
    function frame(t) {
      if (!canvas.isConnected) { window.removeEventListener('mousemove', onMove); return; }
      if (!canvas.clientWidth) { last = 0; proximo(frame, 2); return; } // fora da tela: só confere a volta
      var dt = last ? Math.min(0.05, (t - last) / 1000) : 0.016; last = t;
      var s = t / 1000;
      readVoice(t);
      var focus = !!document.querySelector('.composer:focus-within, .cmp:focus-within');
      var target = voice === 'rec' ? 1 : voice === 'talk' ? 0.85 : voice === 'think' ? 0.6 : voice ? 0.35 : hover ? 0.4 : focus ? 0.25 : 0;
      toneT = voice === 'talk' ? [116, 207, 174] : voice === 'rec' || voice === 'think' ? [74, 160, 175] : [120, 150, 230];
      var k = 1 - Math.exp(-dt * 3.2);
      energy += (target - energy) * k; tx += (mx * 0.16 - tx) * k; ty += (my * 0.12 - ty) * k;
      for (var c = 0; c < 3; c++) tone[c] += (toneT[c] - tone[c]) * k;
      var tr = Math.round(tone[0]) + ',' + Math.round(tone[1]) + ',' + Math.round(tone[2]);
      var breath = 0.018 + energy * 0.035, bspeed = 0.9 + energy * 2.4;
      var R = Math.min(W, H) * 0.42 * (1 + 0.035 * energy + (reduce ? 0 : breath * Math.sin(s * bspeed)));
      if (!reduce) rot += dt * (0.09 + energy * 0.55);
      var cx = W / 2, cy = H / 2, cr = Math.cos(rot + tx), sr = Math.sin(rot + tx), tilt = 0.32 + ty, ct = Math.cos(tilt), st = Math.sin(tilt);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
      var halo = ctx.createRadialGradient(cx, cy, R * 0.2, cx, cy, Math.min(cx, cy, R * 1.9)); // some antes da borda do canvas: sem retângulo em volta da esfera
      halo.addColorStop(0, 'rgba(' + tr + ',' + (0.10 + energy * 0.2).toFixed(3) + ')'); halo.addColorStop(0.55, 'rgba(' + tr + ',' + (0.035 + energy * 0.05).toFixed(3) + ')'); halo.addColorStop(1, 'rgba(' + tr + ',0)');
      ctx.fillStyle = halo; ctx.fillRect(0, 0, W, H);
      var body = ctx.createRadialGradient(cx - R * 0.3, cy - R * 0.35, R * 0.1, cx, cy, R);
      body.addColorStop(0, 'rgba(34,40,62,.55)'); body.addColorStop(1, 'rgba(8,10,18,.8)');
      ctx.fillStyle = body; ctx.beginPath(); ctx.arc(cx, cy, R * 0.985, 0, 6.2832); ctx.fill();
      for (var layer = 0; layer < 2; layer++) {
        ctx.fillStyle = layer ? 'rgba(236,241,255,' + (0.8 + energy * 0.15).toFixed(3) + ')' : 'rgba(' + tr + ',' + (0.38 + energy * 0.12).toFixed(3) + ')';
        ctx.beginPath();
        for (var i = 0; i < N; i++) {
          var p = pts[i];
          var x1 = p.x * cr + p.z * sr, z1 = -p.x * sr + p.z * cr;
          var y2 = p.y * ct - z1 * st, z2 = p.y * st + z1 * ct;
          var front = z2 > 0; if (layer === 1 && !front) continue; if (layer === 0 && front) continue;
          var dep = (z2 + 1) / 2, rr = layer ? 0.45 + dep * 0.75 : 0.35;
          // com a voz, uma onda percorre a superfície de cima para baixo
          var wave = energy > 0.02 ? 1 + energy * 0.05 * Math.sin(s * 4.2 - p.y * 4.5) : 1;
          var tw = reduce ? 1 : 0.85 + 0.15 * Math.sin(s * 1.3 + p.ph);
          var px = cx + x1 * R * wave, py = cy + y2 * R * wave;
          ctx.moveTo(px + rr * tw, py); ctx.arc(px, py, rr * tw, 0, 6.2832);
        }
        ctx.fill();
      }
      // girando sozinha, 30 quadros; com voz, foco ou mouse mexendo, o ritmo da tela
      var agita = energy > 0.03 || target > 0 || Math.abs(mx * 0.16 - tx) + Math.abs(my * 0.12 - ty) > 0.004;
      if (!reduce) proximo(frame, agita ? 60 : 30);
    }
    pede(frame);
  };
})();
