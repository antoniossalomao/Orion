// Efeitos visuais (F17): brilho dos nós do grafo em WebGPU com shaders WGSL (F17.02), vidro fosco sob painéis e
// menus (F17.03, no CSS) e corte automático de efeitos fora da tomada (F17.04).
// Tudo discreto e desligável em Configurações › Geral. Sem WebGPU, ou com os efeitos desligados, o grafo fica
// exatamente como o canvas 2D desenha; nenhuma cor nova entra: o brilho usa a cor do próprio nó.
(function () {
  'use strict';
  var root = document.documentElement;
  var rtMq = window.matchMedia ? matchMedia('(prefers-reduced-transparency: reduce)') : null;
  var camadas = [];

  // ---- estado: a raiz do app (.app) traz fx-0 automático, fx-1 sempre, fx-2 desligados; bat = na bateria;
  // g-0, g-1, g-2 = brilho desligado, sutil ou médio. Sem essas classes vale o padrão (automático, sutil). ----
  function ler() {
    var app = document.querySelector('.app'), c = app ? app.classList : null;
    var modo = c && c.contains('fx-2') ? 2 : c && c.contains('fx-1') ? 1 : 0;
    var bat = !!(c && c.contains('bat')), rt = !!(rtMq && rtMq.matches);
    // automático: na bateria ou com "efeitos de transparência" desligados no Windows, fica o visual leve
    var lite = modo === 2 || (modo === 0 && (bat || rt));
    var g = c && c.contains('g-0') ? 0 : c && c.contains('g-2') ? 2 : 1;
    return { lite: lite, eco: modo === 0 && bat, glow: lite ? 0 : g };
  }
  var atual = { lite: false, eco: false, glow: 1 };
  function aplicar() {
    var e = ler();
    if (e.lite === atual.lite && e.eco === atual.eco && e.glow === atual.glow) return;
    atual = e;
    if (e.lite) root.setAttribute('data-fx-lite', ''); else root.removeAttribute('data-fx-lite');
    if (e.eco) root.setAttribute('data-fx-eco', ''); else root.removeAttribute('data-fx-eco');
    camadas.forEach(function (l) { l.pedir(); });
    fontes.forEach(function (f) { if (!camadas.some(function (l) { return l.fonte === f; })) criar(f); });
  }
  // a raiz do app troca na entrada; só a classe dela é observada (o resto da árvore muda o tempo todo)
  var alvo = null, obs = window.MutationObserver ? new MutationObserver(aplicar) : null;
  function ligar() {
    var app = document.querySelector('.app');
    if (app !== alvo) { alvo = app; if (obs) { obs.disconnect(); if (app) obs.observe(app, { attributes: true, attributeFilter: ['class'] }); } aplicar(); }
  }
  setInterval(ligar, 1500);
  if (rtMq && rtMq.addEventListener) rtMq.addEventListener('change', aplicar);

  // ---- brilho (F17.02): passo claro em meia resolução, desfoque gaussiano separável em meia e em um quarto,
  // e composição somada por cima do grafo (mix-blend-mode: plus-lighter). Só nós acesos e coloridos brilham:
  // texto e anéis brancos têm pouca saturação e ficam de fora. ----
  var WGSL = [
    'struct P { texel: vec2f, dir: vec2f, limiar: f32, forca: f32, a: f32, b: f32 };',
    '@group(0) @binding(0) var amostra: sampler;',
    '@group(0) @binding(1) var tex: texture_2d<f32>;',
    '@group(0) @binding(2) var<uniform> p: P;',
    '@group(0) @binding(3) var tex2: texture_2d<f32>;',
    'struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f };',
    '@vertex fn vs(@builtin(vertex_index) i: u32) -> V {',
    '  var xy = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));',
    '  var o: V; o.pos = vec4f(xy[i], 0.0, 1.0); o.uv = vec2f((xy[i].x + 1.0) * 0.5, (1.0 - xy[i].y) * 0.5); return o;',
    '}',
    'fn media4(uv: vec2f) -> vec4f {',
    '  let o = p.texel * 0.5;',
    '  return (textureSample(tex, amostra, uv + vec2f(-o.x, -o.y)) + textureSample(tex, amostra, uv + vec2f(o.x, -o.y))',
    '        + textureSample(tex, amostra, uv + vec2f(-o.x, o.y)) + textureSample(tex, amostra, uv + vec2f(o.x, o.y))) * 0.25;',
    '}',
    '@fragment fn claro(v: V) -> @location(0) vec4f {',
    '  let c = media4(v.uv);',
    '  let hi = max(c.r, max(c.g, c.b)); let lo = min(c.r, min(c.g, c.b));',
    '  let sat = (hi - lo) / max(hi, 0.0001);',
    '  let k = p.limiar * 0.5;',
    '  var s = clamp(hi - p.limiar + k, 0.0, 2.0 * k); s = s * s / (4.0 * k + 0.0001);',
    '  let w = max(s, hi - p.limiar) / max(hi, 0.0001) * smoothstep(0.1, 0.3, sat);',
    '  return vec4f(c.rgb * w, 1.0);',
    '}',
    '@fragment fn reduz(v: V) -> @location(0) vec4f { return vec4f(media4(v.uv).rgb, 1.0); }',
    '@fragment fn borra(v: V) -> @location(0) vec4f {',
    '  let d = p.dir * p.texel;',
    '  var c = textureSample(tex, amostra, v.uv) * 0.2270270270;',
    '  c += (textureSample(tex, amostra, v.uv + d * 1.3846153846) + textureSample(tex, amostra, v.uv - d * 1.3846153846)) * 0.3162162162;',
    '  c += (textureSample(tex, amostra, v.uv + d * 3.2307692308) + textureSample(tex, amostra, v.uv - d * 3.2307692308)) * 0.0702702703;',
    '  return vec4f(c.rgb, 1.0);',
    '}',
    '@fragment fn junta(v: V) -> @location(0) vec4f {',
    '  let c = clamp((textureSample(tex, amostra, v.uv).rgb * 0.7 + textureSample(tex2, amostra, v.uv).rgb * 0.9) * p.forca, vec3f(0.0), vec3f(1.0));',
    '  return vec4f(c, max(c.r, max(c.g, c.b)));',
    '}'
  ].join('\n');
  var FORCA = [0, 0.8, 1.4], LIMIAR = 0.42;

  var gpu = null;
  function dispositivo() {
    if (!navigator.gpu) return Promise.resolve(null);
    if (!gpu) {
      gpu = navigator.gpu.requestAdapter({ powerPreference: 'low-power' })
        .then(function (a) { return a ? a.requestDevice() : null; })
        .then(function (d) {
          if (d) d.lost.then(function () { gpu = null; camadas.forEach(function (l) { l.perdeu(); }); });
          return d;
        })
        .catch(function () { return null; });
    }
    return gpu;
  }

  function Camada(fonte, saida) {
    var self = this, dev = null, ctx = null, fmt = null, pron = false, pedido = false, falhou = false;
    var pl = {}, samp = null, tex = {}, bgs = [], ubs = [], W = 0, H = 0;
    this.fonte = fonte;
    function montar(d) {
      dev = d; fmt = navigator.gpu.getPreferredCanvasFormat();
      ctx = saida.getContext('webgpu');
      if (!ctx) { falhou = true; return; }
      ctx.configure({ device: dev, format: fmt, alphaMode: 'premultiplied' });
      var mod = dev.createShaderModule({ code: WGSL });
      function cria(frag, f) {
        return dev.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: frag, targets: [{ format: f }] }, primitive: { topology: 'triangle-list' } });
      }
      pl.claro = cria('claro', 'rgba16float'); pl.reduz = cria('reduz', 'rgba16float'); pl.borra = cria('borra', 'rgba16float'); pl.junta = cria('junta', fmt);
      samp = dev.createSampler({ magFilter: 'linear', minFilter: 'linear', addressModeU: 'clamp-to-edge', addressModeV: 'clamp-to-edge' });
      pron = true;
    }
    function textura(w, h, origem) {
      return dev.createTexture({ size: [w, h], format: origem ? 'rgba8unorm' : 'rgba16float',
        usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.RENDER_ATTACHMENT | (origem ? GPUTextureUsage.COPY_DST : 0) });
    }
    function uni(texel, dir) {
      var b = dev.createBuffer({ size: 32, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
      ubs.push(b);
      dev.queue.writeBuffer(b, 0, new Float32Array([texel[0], texel[1], dir[0], dir[1], LIMIAR, FORCA[atual.glow] || 0, 0, 0]));
      return b;
    }
    function grupo(p, t, u, t2) {
      var e = [{ binding: 0, resource: samp }, { binding: 1, resource: t.createView() }, { binding: 2, resource: { buffer: u } }];
      if (t2) e.push({ binding: 3, resource: t2.createView() });
      return dev.createBindGroup({ layout: p.getBindGroupLayout(0), entries: e });
    }
    // texturas e passos dependem do tamanho: refeitos só quando o canvas muda
    function preparar(w, h) {
      Object.keys(tex).forEach(function (k) { tex[k].destroy(); });
      ubs.forEach(function (b) { b.destroy(); }); ubs = [];
      W = w; H = h; saida.width = w; saida.height = h;
      var w2 = Math.max(1, w >> 1), h2 = Math.max(1, h >> 1), w4 = Math.max(1, w >> 2), h4 = Math.max(1, h >> 2);
      tex = { src: textura(w, h, true), a: textura(w2, h2), a2: textura(w2, h2), b: textura(w4, h4), b2: textura(w4, h4) };
      var t1 = [1 / w, 1 / h], t2 = [1 / w2, 1 / h2], t4 = [1 / w4, 1 / h4];
      var passos = [
        [pl.claro, tex.src, uni(t1, [0, 0]), null, tex.a],
        [pl.borra, tex.a, uni(t2, [1, 0]), null, tex.a2],
        [pl.borra, tex.a2, uni(t2, [0, 1]), null, tex.a],
        [pl.reduz, tex.a, uni(t2, [0, 0]), null, tex.b],
        [pl.borra, tex.b, uni(t4, [1, 0]), null, tex.b2],
        [pl.borra, tex.b2, uni(t4, [0, 1]), null, tex.b],
        [pl.borra, tex.b, uni(t4, [1.6, 0]), null, tex.b2],
        [pl.borra, tex.b2, uni(t4, [0, 1.6]), null, tex.b],
        [pl.junta, tex.a, uni(t1, [0, 0]), tex.b, null]
      ];
      bgs = passos.map(function (s) { return { p: s[0], g: grupo(s[0], s[1], s[2], s[3]), u: s[2], out: s[4] }; });
    }
    function desenhar() {
      pedido = false;
      if (!fonte.isConnected) { self.fim(); return; }
      var forca = FORCA[atual.glow] || 0;
      saida.style.display = forca > 0 && !falhou ? '' : 'none';
      if (forca <= 0 || falhou || !pron) return;
      var w = fonte.width, h = fonte.height;
      if (w < 4 || h < 4) return;
      try {
        if (w !== W || h !== H) preparar(w, h);
        var ub = bgs[bgs.length - 1].u;
        dev.queue.writeBuffer(ub, 20, new Float32Array([forca]));
        dev.queue.copyExternalImageToTexture({ source: fonte }, { texture: tex.src, premultipliedAlpha: true }, [w, h]);
        var enc = dev.createCommandEncoder();
        bgs.forEach(function (s) {
          var view = s.out ? s.out.createView() : ctx.getCurrentTexture().createView();
          var pass = enc.beginRenderPass({ colorAttachments: [{ view: view, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 0 } }] });
          pass.setPipeline(s.p); pass.setBindGroup(0, s.g); pass.draw(3); pass.end();
        });
        dev.queue.submit([enc.finish()]);
      } catch (e) {
        // erro de GPU não derruba o grafo: a camada some e o canvas 2D segue sozinho
        falhou = true; saida.style.display = 'none';
      }
    }
    this.pedir = function () { if (!pedido) { pedido = true; requestAnimationFrame(desenhar); } };
    this.perdeu = function () { pron = false; W = H = 0; tex = {}; dispositivo().then(function (d) { if (d && fonte.isConnected) { montar(d); self.pedir(); } }); };
    this.fim = function () {
      Object.keys(tex).forEach(function (k) { tex[k].destroy(); }); tex = {};
      ubs.forEach(function (b) { b.destroy(); }); ubs = [];
      camadas = camadas.filter(function (l) { return l !== self; });
    };
    dispositivo().then(function (d) {
      if (!d) { saida.style.display = 'none'; return; }
      try { montar(d); self.pedir(); } catch (e) { falhou = true; saida.style.display = 'none'; }
    });
  }

  // a GPU só é pedida com o brilho ligado; ligar depois (Configurações) cria a camada sem esperar o grafo mexer
  var fontes = [];
  function criar(fonte) {
    if (atual.glow <= 0 || !fonte.isConnected) return;
    var saida = fonte.parentNode && fonte.parentNode.querySelector('canvas.brilho');
    if (saida) camadas.push(new Camada(fonte, saida));
  }

  window.OrionEfeitos = {
    // Chamado pelo grafo depois de cada quadro desenhado. A camada é o canvas irmão com a classe "brilho".
    quadro: function (fonte) {
      ligar();
      if (fontes.indexOf(fonte) < 0) { fontes = fontes.filter(function (f) { return f.isConnected; }); fontes.push(fonte); }
      for (var i = 0; i < camadas.length; i++) if (camadas[i].fonte === fonte) { if (atual.glow > 0) camadas[i].pedir(); return; }
      criar(fonte);
    },
    // Na bateria (modo automático) as animações contínuas desaceleram ou param.
    economia: function () { return root.hasAttribute('data-fx-eco'); }
  };
  ligar();
})();
