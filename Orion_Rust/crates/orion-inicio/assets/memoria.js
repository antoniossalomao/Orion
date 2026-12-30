// Grafo da Memória: constelação 3D. Câmera orbital (arrastar), pan (Shift/botão direito), zoom (roda),
// perspectiva, profundidade e brilho estelar; forças ao vivo assentam o grafo e param sozinhas.
// Com WebGPU (`memoria_gpu.js`) as forças, nós e arestas vão para a placa de vídeo e este canvas 2D fica só com os
// rótulos; sem ela, ou se ela falhar, tudo volta a ser desenhado aqui, no processador.
(function () {
  'use strict';
  var reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
  var COLORS = ['#6fb3c0', '#d98f6a', '#9fb2ea', '#82cfa6', '#a7abb6', '#e796bf', '#6a6e78'];
  var TIPOS = ['Projeto', 'Área', 'Conceito', 'Pesquisa', 'Recurso', 'Conversa com IA', 'Relatório'];
  var FOCAL = 900;
  function hex(c) { return [parseInt(c.substr(1, 2), 16), parseInt(c.substr(3, 2), 16), parseInt(c.substr(5, 2), 16)]; }
  var RGB = COLORS.map(hex);
  function hash(s) { var h = 2166136261; for (var i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); } return (h >>> 0) / 4294967295; }
  function norm(s) { return s.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, ''); }

  window.OrionMemoria = function (canvas, raw, readNotes, emit) {
    var ctx = canvas.getContext('2d'), dpr = 1, W = 0, H = 0;
    var N = raw.n.length, nodes = [], links = [], adj = [];
    raw.n.forEach(function (a, i) {
      var t = a[1], base = t < 2 ? 4.6 : t === 2 ? 3.1 : 2.2, lb = a[0];
      nodes.push({ i: i, label: lb, nl: norm(lb + ' ' + a[5] + ' ' + raw.f[a[2]]), t: t, folder: raw.f[a[2]], date: a[3], status: a[4], tags: a[5], path: a[8] || '',
        x: a[6] * 1.1, y: a[7] * 1.1, z: (hash(lb) - 0.5) * 340, vx: 0, vy: 0, vz: 0, r: base, deg: 0, hub: false, read: readNotes.indexOf(lb) >= 0 });
      adj.push([]);
    });
    var seen = {};
    for (var e = 0; e + 1 < raw.e.length; e += 2) {
      var a = raw.e[e], b = raw.e[e + 1];
      var kk = a < b ? a * N + b : b * N + a;
      if (a !== b && a < N && b < N && !seen[kk]) { seen[kk] = 1; links.push([a, b]); adj[a].push(b); adj[b].push(a); }
    }
    nodes.forEach(function (n, i) { adj[i] = Array.from(new Set(adj[i])); n.deg = adj[i].length; n.hub = n.deg >= 38; });
    ['x', 'y', 'z'].forEach(function (ax) { // mesma dispersão nos três eixos: a nuvem nasce redonda
      var mu = 0, v = 0; nodes.forEach(function (n) { mu += n[ax]; }); mu /= N; nodes.forEach(function (n) { v += (n[ax] - mu) * (n[ax] - mu); });
      var f = 120 / (Math.sqrt(v / N) || 1); nodes.forEach(function (n) { n[ax] = (n[ax] - mu) * f; });
    });
    // fração do raio da esfera de cada nota (hubs no miolo, soltas na borda); igual no processador e na placa de vídeo
    var gfac = nodes.map(function (n) { var h = hash(n.label + 'r'); return n.deg > 20 ? 0.4 * (0.6 + 0.4 * h) : 0.68 + 0.32 * h; });
    var dates = Array.from(new Set(nodes.map(function (n) { return n.date; }).filter(Boolean))).sort();
    // linha do tempo: índice da data de cada nota (-1 sem data) e quantas notas nasceram em cada dia
    var dix = {}; dates.forEach(function (d, i) { dix[d] = i; });
    var hist = dates.map(function () { return 0; }), tall = [0, 0, 0, 0, 0, 0, 0];
    nodes.forEach(function (n) { n.di = n.date ? dix[n.date] : -1; if (n.di >= 0) hist[n.di]++; if (n.t < 7) tall[n.t]++; });

    var S = { filt: [true, true, true, true, true, false, false].map(function (_, i) { return i < 6; }), q: '', read: false, cut: dates.length - 1,
      F: { c: 0.5, r: 0.5, l: 0.5, d: 0.5 }, play: false, playT: 0, tl: false, k0: 1, sel: -1, hov: -1, local: null, k: 1, px: 0, py: 0, rot: 0.55, pitch: 0.42, spin: !reduce, fv: 0, lastF: -1, alpha: 1, fitAtRest: true, dirty: true, drag: null, mx: 0, my: 0 };
    S.filt[6] = false;

    // ---- forças (repulsão limitada por grade, molas dos links, gravidade esférica) ----
    function params() {
      // Forças ajustáveis (mesmos controles do Memória original; 0,5 em todos = comportamento padrão).
      var chg = 4 * Math.pow(20, S.F.r) / 18, distS = (25 + S.F.d * 135) / 92.5, linkS = (0.05 + S.F.l * 0.95) / 0.525;
      // raio da nuvem: repulsão e distância dos links abrem, força central fecha (sem isso os controles quase não mudavam a forma)
      var R = 210 * Math.max(0.55, Math.min(1.7, Math.pow(chg, 0.3))) * Math.pow(distS, 0.6) * (1.5 - S.F.c);
      return { alpha: S.alpha, chg: chg, distS: distS, linkS: linkS, R: R };
    }
    function step() {
      var P = params(), chg = P.chg, distS = P.distS, linkS = P.linkS, R = P.R, cell = 110, grid = {}, i, j;
      // célula pelo piso nos dois lados (antes a inserção truncava e a busca usava o piso: perto da origem faltavam pares)
      for (i = 0; i < N; i++) { var n = nodes[i]; var key = Math.floor(n.x / cell) + ',' + Math.floor(n.y / cell) + ',' + Math.floor(n.z / cell); (grid[key] = grid[key] || []).push(i); }
      for (i = 0; i < N; i++) {
        var p = nodes[i], cx = Math.floor(p.x / cell), cy = Math.floor(p.y / cell), cz = Math.floor(p.z / cell);
        for (var dx = -1; dx <= 1; dx++) for (var dy = -1; dy <= 1; dy++) for (var dz = -1; dz <= 1; dz++) {
          var g = grid[(cx + dx) + ',' + (cy + dy) + ',' + (cz + dz)]; if (!g) continue;
          for (var q = 0; q < g.length; q++) {
            j = g[q]; if (j <= i) continue;
            var o = nodes[j], ex = p.x - o.x, ey = p.y - o.y, ez = p.z - o.z, d2 = ex * ex + ey * ey + ez * ez + 40;
            if (d2 > cell * cell) continue;
            var f = Math.min(7, 2600 * chg / d2) * S.alpha, d = Math.sqrt(d2); ex /= d; ey /= d; ez /= d;
            p.vx += ex * f; p.vy += ey * f; p.vz += ez * f; o.vx -= ex * f; o.vy -= ey * f; o.vz -= ez * f;
          }
        }
      }
      for (i = 0; i < links.length; i++) {
        var A = nodes[links[i][0]], B = nodes[links[i][1]], ux = B.x - A.x, uy = B.y - A.y, uz = B.z - A.z, dl = Math.sqrt(ux * ux + uy * uy + uz * uz) + 0.01;
        var k = (dl - 46 * distS) / dl * 0.035 * linkS * S.alpha; ux *= k; uy *= k; uz *= k;
        A.vx += ux; A.vy += uy; A.vz += uz; B.vx -= ux; B.vy -= uy; B.vz -= uz;
      }
      for (i = 0; i < N; i++) {
        var m = nodes[i], r = Math.sqrt(m.x * m.x + m.y * m.y + m.z * m.z) + 0.01;
        // preenche uma esfera: hubs no miolo, notas soltas na borda
        var want = R * gfac[i];
        var pull = (r - want) / r * 0.22 * Math.max(S.alpha, 0.3);
        m.vx -= m.x * pull; m.vy -= m.y * pull; m.vz -= m.z * pull;
        var sp = Math.hypot(m.vx, m.vy, m.vz); if (sp > 14) { m.vx *= 14 / sp; m.vy *= 14 / sp; m.vz *= 14 / sp; }
        m.x += m.vx; m.y += m.vy; m.z += m.vz; m.vx *= 0.82; m.vy *= 0.82; m.vz *= 0.82;
      }
      S.alpha *= 0.985;
    }

    // ---- projeção ----
    var proj = new Array(N);
    function project() {
      var cr = Math.cos(S.rot), sr = Math.sin(S.rot), cp = Math.cos(S.pitch), sp = Math.sin(S.pitch), cx = W / 2 + S.px, cy = H / 2 + S.py;
      for (var i = 0; i < N; i++) {
        var n = nodes[i], x1 = n.x * cr + n.z * sr, z1 = -n.x * sr + n.z * cr, y2 = n.y * cp - z1 * sp, z2 = n.y * sp + z1 * cp;
        var s = FOCAL / (FOCAL + z2 * 0.9), pr = proj[i] || (proj[i] = {});
        pr.x = cx + x1 * s * S.k; pr.y = cy + y2 * s * S.k; pr.s = s; pr.z = z2; pr.ok = visible(i);
      }
    }
    // grafo local: vizinhos de 1 ou 2 saltos, calculados uma vez por troca (antes, a cada nó em cada quadro)
    var localKey = '', localIn = null;
    function inLocal(i) {
      if (!S.local) return true;
      var key = S.local.c + ':' + S.local.d;
      if (key !== localKey) {
        localKey = key; localIn = new Uint8Array(N); var c = S.local.c; localIn[c] = 1;
        adj[c].forEach(function (m) { localIn[m] = 1; if (S.local.d >= 2) adj[m].forEach(function (x) { localIn[x] = 1; }); });
      }
      return localIn[i] === 1;
    }
    function visible(i) { var n = nodes[i]; return S.filt[n.t] && n.di <= S.cut && inLocal(i); }
    // nota que nasceu no dia da alça: ganha um anel fino enquanto a linha do tempo está em uso
    function fresh(i) { return S.tl && nodes[i].di === S.cut; }
    var qn = '', qRaw = '';
    function matches(i) { if (S.q !== qRaw) { qRaw = S.q; qn = norm(S.q); } return S.q && nodes[i].nl.indexOf(qn) >= 0; }
    function nbOf(i) { return i >= 0 ? adj[i] : []; }

    function fit() {
      S.k = 1; S.px = S.py = 0; project();
      var xs = [], ys = [];
      for (var i = 0; i < N; i++) if (proj[i].ok) { xs.push(proj[i].x); ys.push(proj[i].y); }
      if (!xs.length) return;
      xs.sort(function (a, b) { return a - b; }); ys.sort(function (a, b) { return a - b; });
      var lo = Math.floor(xs.length * 0.02), hi = Math.max(lo, Math.ceil(xs.length * 0.98) - 1);
      var minx = xs[lo], maxx = xs[hi], miny = ys[lo], maxy = ys[hi];
      S.k = Math.max(0.2, Math.min(6, Math.min((W - 160) / (maxx - minx + 1), (H - 150) / (maxy - miny + 1))));
      project();
      var cx = 0, cy = 0, c = 0;
      for (i = 0; i < N; i++) if (proj[i].ok) { cx += proj[i].x; cy += proj[i].y; c++; }
      S.px += W / 2 - cx / c; S.py += H / 2 - cy / c; S.k0 = S.k; S.dirty = true;
    }

    function shown() { var c = 0; for (var i = 0; i < N; i++) if (visible(i)) c++; return c; }
    function vlinks() { var c = 0; for (var i = 0; i < links.length; i++) if (visible(links[i][0]) && visible(links[i][1])) c++; return c; }
    // por tipo: notas até a data da alça, sem contar o próprio filtro (o chip mostra quantas voltam ao ligar)
    function types() { var c = [0, 0, 0, 0, 0, 0, 0]; for (var i = 0; i < N; i++) { var n = nodes[i]; if (n.t < 7 && n.di <= S.cut && inLocal(i)) c[n.t]++; } return c; }
    function stats() { emit({ k: 'stats', shown: shown(), total: N, links: vlinks(), dates: dates.length, date: dates[S.cut] || '', first: dates[0] || '', cut: S.cut, types: types(), fresh: hist[S.cut] || 0 }); }
    function emitSel() {
      if (S.sel < 0) { emit({ k: 'sel', node: null }); return; }
      var n = nodes[S.sel];
      emit({ k: 'sel', node: { i: n.i, label: n.label, path: n.path, tipo: n.t, tipoNome: TIPOS[n.t], folder: n.folder, date: n.date, status: n.status, tags: n.tags, deg: n.deg, local: S.local ? S.local.d : 0,
        nb: adj[S.sel].slice().sort(function (a, b) { return nodes[b].deg - nodes[a].deg; }).slice(0, 12).map(function (j) { return { i: j, label: nodes[j].label, tipo: nodes[j].t }; }) } });
    }

    // ---- desenho ----
    var gpu = null, gpuDead = false, styleBuf = new Uint32Array(N), orderBuf = new Uint32Array(N);
    function draw() {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
      project();
      if (gpu) styleBuf.fill(0);
      // foco com esmaecer: ao sair do nó, o destaque some aos poucos em vez de cortar
      var focus = S.sel >= 0 ? S.sel : S.hov; if (focus < 0 && S.fv > 0.01 && S.lastF >= 0 && S.lastF < N) focus = S.lastF;
      var fv = focus >= 0 ? Math.max(S.fv, 0.0001) : 0, fnb = nbOf(focus), fset = {}; fnb.forEach(function (j) { fset[j] = 1; });
      var hasQ = !!S.q;
      function lit(i) {
        if (hasQ) return matches(i);
        if (S.read) return nodes[i].read;
        if (focus >= 0) return i === focus || fset[i];
        return true;
      }
      // arestas
      var ea = Math.min(0.085, 0.4 / Math.sqrt(links.length / 600 + 1)), edgeA = ea * (hasQ || S.read ? 0.45 : 1 - 0.55 * fv);
      var fc = focus >= 0 ? RGB[nodes[focus].t] : null, fa = focus >= 0 ? fv * Math.max(0.15, Math.min(0.5, 1.05 / Math.sqrt(Math.max(1, fnb.length)))) : 0;
      if (!gpu) {
        ctx.lineWidth = 0.6; ctx.strokeStyle = 'rgba(150,164,214,' + edgeA.toFixed(3) + ')'; ctx.beginPath();
        for (var l = 0; l < links.length; l++) {
          var a = proj[links[l][0]], b = proj[links[l][1]]; if (!a.ok || !b.ok) continue;
          ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y);
        }
        ctx.stroke();
        if (focus >= 0) {
          ctx.strokeStyle = 'rgba(' + fc[0] + ',' + fc[1] + ',' + fc[2] + ',' + fa.toFixed(2) + ')'; ctx.lineWidth = 1.05; ctx.beginPath();
          fnb.forEach(function (j) { if (proj[focus].ok && proj[j].ok) { ctx.moveTo(proj[focus].x, proj[focus].y); ctx.lineTo(proj[j].x, proj[j].y); } });
          ctx.stroke();
        }
      }
      // estrelas, do fundo para a frente; na placa de vídeo sem corte pela borda (as posições dela podem estar um quadro à frente)
      var order = []; for (var i = 0; i < N; i++) if (proj[i].ok && (gpu || (proj[i].x > -40 && proj[i].y > -40 && proj[i].x < W + 40 && proj[i].y < H + 40))) order.push(i);
      order.sort(function (a, b) { return proj[b].z - proj[a].z; });
      var zmin = 1e9, zmax = -1e9; order.forEach(function (i) { zmin = Math.min(zmin, proj[i].z); zmax = Math.max(zmax, proj[i].z); });
      var zr = Math.max(1, zmax - zmin), labels = [], kr = S.k / S.k0;
      order.forEach(function (i) {
        var n = nodes[i], p = proj[i], on = lit(i), depth = (p.z - zmin) / zr;
        var rr = n.r * p.s * S.k0 * 0.5 * (0.5 + 0.5 * Math.min(2.2, Math.sqrt(kr))) * Math.sqrt(kr > 1 ? kr : 1) * 1.9, isf = i === focus, br = 1 - 0.52 * depth;
        var star = n.t < 2 || n.hub || isf || (S.read && n.read), ring = i === S.sel || (S.read && n.read), nr = rr * (isf ? 1.28 : 1);
        var novo = on && fresh(i) && i !== S.sel;
        if (gpu) styleBuf[i] = 1 | (on ? 2 : 0) | (star ? 4 : 0) | (isf ? 8 : 0) | (ring ? 16 : 0) | (novo ? 32 : 0) | (n.t << 8);
        else {
          var c = RGB[n.t], tc = [c[0] + (150 - c[0]) * depth * 0.25 | 0, c[1] + (170 - c[1]) * depth * 0.25 | 0, c[2] + (230 - c[2]) * depth * 0.25 | 0];
          var col = 'rgba(' + tc[0] + ',' + tc[1] + ',' + tc[2] + ',';
          if (on && star) {
            [[4.2, 0.045], [2.7, 0.085], [1.7, 0.16]].forEach(function (g) {
              ctx.fillStyle = col + (g[1] * (isf ? 1 : 0.62) * br * 1.4).toFixed(3) + ')'; ctx.beginPath(); ctx.arc(p.x, p.y, rr * g[0] * (isf ? 1.25 : 1), 0, 6.2832); ctx.fill();
            });
          }
          var offA = hasQ || S.read ? 0.12 : 0.97 * Math.max(0.55, br) * (1 - fv) + 0.12 * fv;
          ctx.fillStyle = col + (on ? 0.97 * Math.max(0.55, br) : offA).toFixed(3) + ')'; ctx.beginPath(); ctx.arc(p.x, p.y, nr, 0, 6.2832); ctx.fill();
          if (on) {
            ctx.fillStyle = 'rgba(255,255,255,' + (0.55 * br).toFixed(3) + ')'; ctx.beginPath(); ctx.arc(p.x, p.y, nr * 0.46, 0, 6.2832); ctx.fill();
            if (star && nr > 3) {
              var L = nr * (isf ? 5 : 3.6); ctx.strokeStyle = 'rgba(255,255,255,' + (0.3 * br).toFixed(3) + ')'; ctx.lineWidth = 0.6;
              ctx.beginPath(); ctx.moveTo(p.x - L, p.y); ctx.lineTo(p.x + L, p.y); ctx.moveTo(p.x, p.y - L); ctx.lineTo(p.x, p.y + L); ctx.stroke();
            }
          }
          if (novo) { ctx.strokeStyle = 'rgba(232,236,244,' + (0.5 * Math.max(0.6, br)).toFixed(3) + ')'; ctx.lineWidth = 0.9; ctx.beginPath(); ctx.arc(p.x, p.y, nr + 2.6, 0, 6.2832); ctx.stroke(); }
          if (ring) { ctx.strokeStyle = 'rgba(240,243,248,.9)'; ctx.lineWidth = 1.3; ctx.beginPath(); ctx.arc(p.x, p.y, nr + 3.2, 0, 6.2832); ctx.stroke(); }
        }
        var showLbl = on && (isf || n.t < 2 || (n.hub && kr >= 0.72) || (hasQ && matches(i)) || (S.read && n.read) || (focus >= 0 && fset[i] && n.deg > 10) || (kr > 1.45 && n.deg >= 8) || kr > 2.15);
        if (showLbl && (depth < 0.78 || isf || S.hov === i || S.sel === i)) {
          labels.push({ i: i, x: p.x, y: p.y + nr + 4.5, pri: (isf ? 1e6 : 0) + (S.hov === i ? 5e5 : 0) + (hasQ && matches(i) ? 1e5 : 0) + (n.t === 0 ? 2e4 : n.t === 1 ? 1e4 : 0) + n.deg + (1 - depth) * 60 });
        }
      });
      // rótulos: pílulas escuras sem sobreposição
      labels.sort(function (a, b) { return b.pri - a.pri; });
      // com milhares de notas, tenta no máximo 1.500 rótulos por quadro (os de maior prioridade) e guarda as larguras
      var placed = [], tried = 0; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
      labels.forEach(function (lb) {
        if (++tried > 1500 || placed.length >= 400) return;
        var n = nodes[lb.i], isf = lb.i === focus, big = isf || n.t < 2 || n.hub, max = isf ? 42 : 28;
        var txt = n.label.length > max ? n.label.slice(0, max - 1) + '…' : n.label, fs = isf ? 13.5 : big ? 12.5 : 11.5;
        ctx.font = '400 ' + fs + 'px Geist, system-ui, sans-serif';
        var wk = fs + '|' + txt; if (!n.tw || n.tw[0] !== wk) n.tw = [wk, ctx.measureText(txt).width];
        var tw = n.tw[1], bx = [lb.x - tw / 2 - 6, lb.y - 1.5, lb.x + tw / 2 + 6, lb.y + fs + 5];
        if (bx[0] < 6 || bx[2] > W - 6 || bx[1] < 6 || bx[3] > H - 6) return;
        for (var k = 0; k < placed.length; k++) { var o = placed[k]; if (!(bx[2] < o[0] || bx[0] > o[2] || bx[3] < o[1] || bx[1] > o[3])) return; }
        placed.push(bx);
        ctx.fillStyle = 'rgba(6,8,14,.72)'; ctx.beginPath();
        if (ctx.roundRect) ctx.roundRect(bx[0], bx[1], bx[2] - bx[0], bx[3] - bx[1], 7); else ctx.rect(bx[0], bx[1], bx[2] - bx[0], bx[3] - bx[1]);
        ctx.fill();
        ctx.fillStyle = isf ? '#f3f5f8' : 'rgba(240,242,245,.94)'; ctx.fillText(txt, lb.x, (bx[1] + bx[3]) / 2 + 0.5);
      });
      if (gpu) {
        for (var oi = 0; oi < order.length; oi++) orderBuf[oi] = order[oi];
        gpu.render({ W: W, H: H, dpr: dpr, cx: W / 2 + S.px, cy: H / 2 + S.py, rot: S.rot, pitch: S.pitch, k: S.k, k0: S.k0, zmin: zmin, zr: zr, fv: fv, dim: hasQ || S.read, focal: FOCAL,
          edge: [150 / 255, 164 / 255, 214 / 255, edgeA * Math.min(1, 0.6 * dpr)] }, styleBuf, orderBuf, order.length,
          focus >= 0 && proj[focus].ok ? { a: focus, list: fnb.filter(function (j) { return proj[j].ok; }), rgba: [fc[0] / 255, fc[1] / 255, fc[2] / 255, fa * Math.min(1, 1.05 * dpr)] } : null);
      }
    }

    // ---- laço ----
    var last = 0, spinAt = 0;
    function frame(t) {
      if (!canvas.isConnected) { fechar(); return; }
      var dt = Math.min(0.05, (t - last) / 1000 || 0.016); last = t;
      if (canvas.clientWidth !== W || canvas.clientHeight !== H || dpr !== (window.devicePixelRatio || 1)) resize();
      var wantF = S.sel >= 0 || S.hov >= 0 ? 1 : 0; if (wantF) S.lastF = S.sel >= 0 ? S.sel : S.hov;
      if (S.fv !== wantF) { S.fv = reduce || Math.abs(wantF - S.fv) < 0.01 ? wantF : S.fv + (wantF - S.fv) * (1 - Math.exp(-dt * 12)); S.dirty = true; }
      if (S.play) { // um dia por passo; a régua inteira leva uns 12 s (com poucas datas, até 0,6 s por dia)
        S.playT += dt;
        var per = Math.max(0.08, Math.min(0.6, 12 / Math.max(1, dates.length)));
        if (S.playT >= per) { S.playT = 0; if (S.cut < dates.length - 1) { S.cut++; dropHidden(); stats(); S.dirty = true; } if (S.cut >= dates.length - 1) { S.play = false; emit({ k: 'play', v: false }); } }
      }
      var busyGpu = gpu && !gpu.ready(); // placa ainda com o quadro anterior: este espera
      if (S.alpha > 0.002 && !busyGpu) {
        if (gpu) {
          var batch = []; for (var s = 0; s < (reduce ? 40 : 3) && S.alpha > 0.002; s++) { batch.push(params()); S.alpha *= 0.985; }
          gpu.simulate(batch); gpu.readback();
          if (S.alpha <= 0.002) { var g0 = gpu; g0.sync().then(function () { if (gpu === g0) atRest(); }, noop); }
        } else { for (var s2 = 0; s2 < (reduce ? 40 : 3) && S.alpha > 0.002; s2++) step(); if (S.alpha <= 0.002) atRest(); }
        S.dirty = true;
      }
      // Configurações › Geral › Movimento reduzido para a rotação, além da preferência do sistema;
      // na bateria (efeitos automáticos) o grafo também para de girar sozinho (F17.04)
      var eco = window.OrionEfeitos && OrionEfeitos.economia();
      if (S.spin && !S.drag && S.sel < 0 && !eco && !document.querySelector('.app.m-red')) {
        // giro lento: redesenha 30 vezes por segundo (20 sem o foco da janela), não no ritmo da tela
        S.rot += dt * 0.045;
        if (t - spinAt >= (document.hasFocus() ? 30 : 48)) { spinAt = t; S.dirty = true; }
      }
      // o brilho (F17.02) lê os nós de onde eles são desenhados: o canvas da placa de vídeo ou o 2D
      if (S.dirty && !busyGpu) { S.dirty = false; var t0 = performance.now(); draw(); meter.ms += performance.now() - t0; meter.draws++; if (window.OrionEfeitos) OrionEfeitos.quadro(gpu ? gpu.canvas : canvas); }
      if (t - meter.t0 >= 1000) { if (S.perf) emitPerf(t); meter.t0 = t; meter.draws = 0; meter.ms = 0; }
      // com a janela escondida ou minimizada (orion-ui/assets/pausa.js), o laço espera ela voltar
      if (window.OrionPausa) OrionPausa.quadro(frame); else requestAnimationFrame(frame);
    }
    function atRest() { if (S.fitAtRest) { S.fitAtRest = false; fit(); } stats(); S.dirty = true; }
    function noop() { /* falha já tratada em `lost` */ }
    // medidor do painel Ajustes: quadros desenhados por segundo e tempo do processador por quadro
    var meter = { t0: 0, draws: 0, ms: 0 };
    function emitPerf(t) {
      var secs = Math.max(0.001, (t - meter.t0) / 1000);
      emit({ k: 'perf', gpu: !!gpu, quer: !!(window.OrionMemoriaGpu && OrionMemoriaGpu.wanted()), nome: gpu ? gpu.name : '', n: N, e: links.length,
        fps: meter.t0 ? Math.round(meter.draws / secs) : 0, ms: meter.draws ? Math.round(meter.ms / meter.draws * 10) / 10 : 0 });
    }
    function resize() {
      dpr = window.devicePixelRatio || 1; W = canvas.clientWidth; H = canvas.clientHeight;
      canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr); S.dirty = true;
    }

    // ---- ponteiro ----
    function pick(x, y) {
      var best = -1, bd = 1e9;
      for (var i = 0; i < N; i++) { var p = proj[i]; if (!p || !p.ok) continue; var d = Math.hypot(p.x - x, p.y - y), r = Math.max(7, nodes[i].r * S.k * p.s + 3); if (d < r && d - r * 0.25 < bd) { bd = d - r * 0.25; best = i; } }
      return best;
    }
    function pos(e) { var r = canvas.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; }
    canvas.addEventListener('contextmenu', function (e) { e.preventDefault(); });
    canvas.addEventListener('mousedown', function (e) { var p = pos(e); S.drag = { x: p[0], y: p[1], pan: e.shiftKey || e.button === 2, moved: false }; S.spin = false; });
    function onUp(e) {
      var d = S.drag; S.drag = null; if (!d) return;
      if (!d.moved) { var p = pos(e), h = pick(p[0], p[1]); S.sel = h === S.sel ? -1 : h; if (S.sel < 0) S.local = null; emitSel(); stats(); S.dirty = true; }
    }
    function onMove(e) {
      var p = pos(e);
      if (S.drag) {
        var dx = p[0] - S.drag.x, dy = p[1] - S.drag.y; if (Math.abs(dx) + Math.abs(dy) > 3) S.drag.moved = true;
        if (S.drag.moved) { if (S.drag.pan) { S.px += dx; S.py += dy; } else { S.rot += dx * 0.0072; S.pitch = Math.max(-1.45, Math.min(1.45, S.pitch + dy * 0.0072)); } S.drag.x = p[0]; S.drag.y = p[1]; S.dirty = true; }
        return;
      }
      if (p[0] < 0 || p[1] < 0 || p[0] > W || p[1] > H) return;
      var h = pick(p[0], p[1]); if (h !== S.hov) { S.hov = h; canvas.style.cursor = h >= 0 ? 'pointer' : 'grab'; S.dirty = true; }
    }
    window.addEventListener('mouseup', onUp);
    window.addEventListener('mousemove', onMove);
    // a página saiu: solta a placa de vídeo e os ouvintes da janela (sem isso cada visita à Memória deixava
    // um dispositivo WebGPU vivo)
    function fechar() {
      window.removeEventListener('mouseup', onUp);
      window.removeEventListener('mousemove', onMove);
      gpuTry++; gpuDead = true;
      var g = gpu; gpu = null; if (g) g.destroy();
    }
    canvas.addEventListener('wheel', function (e) {
      e.preventDefault(); var p = pos(e), f = Math.exp(-e.deltaY * 0.0014), nk = Math.max(0.2, Math.min(6, S.k * f)), r = nk / S.k;
      S.px = (p[0] - W / 2) * (1 - r) + S.px * r; S.py = (p[1] - H / 2) * (1 - r) + S.py * r; S.k = nk; S.spin = false; S.dirty = true;
    }, { passive: false });

    // ---- comandos vindos da interface ----
    function cmd(c) {
      switch (c.k) {
        case 'filt': S.filt = c.v; if (S.sel >= 0 && !visible(S.sel)) { S.sel = -1; S.local = null; emitSel(); } stats(); break;
        case 'q': S.q = c.v || ''; break;
        case 'read': S.read = !!c.v; break;
        case 'zoom': S.k = Math.max(0.2, Math.min(6, S.k * c.v)); break;
        case 'fit': fit(); break;
        case 'force': S.F[c.i] = c.v; S.alpha = Math.max(S.alpha, 0.6); S.fitAtRest = false; break; // sem reenquadrar: a mudança de tamanho fica visível
        case 'forceReset': S.F = { c: 0.5, r: 0.5, l: 0.5, d: 0.5 }; S.alpha = 1; S.fitAtRest = true; break;
        case 'cut': S.cut = Math.max(0, Math.min(dates.length - 1, c.v | 0)); S.tl = true; S.play = false; dropHidden(); stats(); break;
        case 'play': // do fim, recomeça do primeiro dia
          S.play = !!c.v && dates.length > 1; S.playT = 0; S.tl = S.tl || S.play;
          if (S.play && S.cut >= dates.length - 1) { S.cut = 0; dropHidden(); stats(); }
          if (!S.play) emit({ k: 'play', v: false });
          break;
        case 'select': S.sel = c.v; S.local = null; if (c.v >= 0) centre(c.v); emitSel(); break;
        case 'local': if (S.sel >= 0) { var d = S.local && S.local.c === S.sel ? S.local.d : 0; S.local = d === 0 ? { c: S.sel, d: 1 } : d === 1 ? { c: S.sel, d: 2 } : null; emitSel(); stats(); } break;
        case 'perf': S.perf = !!c.v; if (S.perf) emitPerf(performance.now()); break;
        case 'gpu': setGpu(!!c.v); break;
        case 'selectByLabel': for (var i = 0; i < N; i++) if (nodes[i].label === c.v) { S.sel = i; centre(i); emitSel(); break; } break;
      }
      S.dirty = true;
    }
    function dropHidden() { if (S.sel >= 0 && !visible(S.sel)) { S.sel = -1; S.local = null; emitSel(); } }
    function centre(i) { project(); S.px += W / 2 - proj[i].x; S.py += H / 2 - proj[i].y; }

    // ---- placa de vídeo (reserva: o processador) ----
    function lost(why) {
      gpuDead = true; if (window.console) console.warn('[grafo] voltando ao processador:', why);
      var g = gpu; gpu = null; if (g) g.destroy(); S.dirty = true; if (S.perf) emitPerf(performance.now());
    }
    var gpuTry = 0; // cada abertura tem um número: só a mais nova pode virar a placa em uso
    function tryGpu(warm) {
      var snap = nodes.map(function (n) { return [n.x, n.y, n.z]; }), alpha0 = S.alpha, id = ++gpuTry, mine = null;
      gpuDead = false;
      return OrionMemoriaGpu.create(canvas, { nodes: nodes, links: links, adj: adj, gfac: gfac }, lost).then(function (g) {
        // ligar, desligar e ligar rápido abria duas: a mais velha ficava viva, com um quadro parado por baixo
        if (gpuDead || id !== gpuTry || gpu || !canvas.isConnected || !OrionMemoriaGpu.wanted()) { g.destroy(); throw new Error(gpuDead ? 'perdida ao abrir' : 'desligada enquanto abria'); }
        gpu = mine = g;
        if (!warm) return;
        // mesmo aquecimento do processador, num só envio por bloco
        var total = reduce ? 320 : 240, batch = [];
        for (var z = 0; z < total && S.alpha > 0.002; z++) { batch.push(params()); S.alpha *= 0.985; if (batch.length === g.maxSteps) { g.simulate(batch); batch = []; } }
        g.simulate(batch);
        return g.sync().then(function () { if (gpu !== g) throw new Error('perdida no aquecimento'); fit(); if (S.sel >= 0) centre(S.sel); });
      }).catch(function (e) {
        if (window.console) console.warn('[grafo] sem placa de vídeo, desenhando no processador:', e && e.message || e);
        if (mine) { if (gpu === mine) gpu = null; mine.destroy(); }
        if (warm) { nodes.forEach(function (n, i) { n.x = snap[i][0]; n.y = snap[i][1]; n.z = snap[i][2]; }); S.alpha = alpha0; warmCpu(); }
      });
    }
    function setGpu(on) {
      if (!window.OrionMemoriaGpu) return;
      OrionMemoriaGpu.setWanted(on);
      // desligar troca na hora: o processador segue das últimas posições lidas (no máximo alguns quadros atrás)
      if (!on) gpuTry++; // abertura pendente não vale mais
      if (!on && gpu) { var g = gpu; gpu = null; g.destroy(); S.dirty = true; if (S.perf) emitPerf(performance.now()); }
      else if (on && !gpu) tryGpu(false).then(function () { S.dirty = true; if (S.perf) emitPerf(performance.now()); });
    }
    // no processador, o aquecimento tem teto de 2 s: com milhares de notas ele travava a janela por quase um minuto
    function warmCpu() {
      var t0 = performance.now();
      if (reduce) { S.alpha = 1; for (var z = 0; z < 320 && S.alpha > 0.002 && performance.now() - t0 < 2000; z++) step(); fit(); }
      else { // abre já com a forma aproximada e deixa as forças acabarem ao vivo
        for (var z2 = 0; z2 < 240 && S.alpha > 0.002 && performance.now() - t0 < 2000; z2++) step(); fit();
      }
    }
    function start() { emit({ k: 'hist', v: hist, all: tall }); stats(); emitSel(); S.dirty = true; requestAnimationFrame(frame); }

    resize();
    if (window.OrionMemoriaGpu && OrionMemoriaGpu.wanted()) tryGpu(true).then(start);
    else { warmCpu(); start(); }
    return { cmd: cmd, nodes: nodes, state: S, gpu: function () { return gpu; } };
  };
})();
