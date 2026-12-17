// Grafo da Memória na placa de vídeo (F16.02 a F16.04): WebGPU dentro da WebView2, a mesma API e a mesma WGSL do wgpu.
// As forças (repulsão com corte por grade, molas dos links, esfera) rodam em compute shaders; nós e arestas são desenhados
// com a câmera orbital no vertex shader. O canvas 2D (`memoria.js`) segue por cima com os rótulos e é a reserva:
// sem WebGPU, com adaptador por software, com erro de validação ou com o dispositivo perdido, o grafo volta ao processador.
(function () {
  'use strict';
  var KEY = 'orion.grafo.gpu';
  var WG = 64;

  // ---- WGSL: física ----
  var SIM = 'struct Sim { n: u32, mask: u32, cell: f32, alpha: f32, chg: f32, distS: f32, linkS: f32, R: f32 };\n';
  var HASH_FN =
    'fn cellOf(p: vec3<f32>, cell: f32) -> vec3<i32> { return vec3<i32>(floor(p / cell)); }\n' +
    'fn hashOf(c: vec3<i32>, mask: u32) -> u32 { let u = bitcast<vec3<u32>>(c); return ((u.x * 73856093u) ^ (u.y * 19349663u) ^ (u.z * 83492791u)) & mask; }\n';

  var CS_CLEAR = SIM +
    '@group(0) @binding(0) var<storage, read_write> counts: array<u32>;\n' +
    '@group(0) @binding(1) var<uniform> U: Sim;\n' +
    '@compute @workgroup_size(' + WG + ') fn main(@builtin(global_invocation_id) g: vec3<u32>) { if (g.x <= U.mask) { counts[g.x] = 0u; } }\n';

  var CS_COUNT = SIM + HASH_FN +
    '@group(0) @binding(0) var<storage, read> pos: array<vec4<f32>>;\n' +
    '@group(0) @binding(1) var<storage, read_write> counts: array<atomic<u32>>;\n' +
    '@group(0) @binding(2) var<storage, read_write> slot: array<vec2<u32>>;\n' +
    '@group(0) @binding(3) var<uniform> U: Sim;\n' +
    '@compute @workgroup_size(' + WG + ') fn main(@builtin(global_invocation_id) g: vec3<u32>) {\n' +
    '  let i = g.x; if (i >= U.n) { return; }\n' +
    '  let h = hashOf(cellOf(pos[i].xyz, U.cell), U.mask);\n' +
    '  slot[i] = vec2<u32>(h, atomicAdd(&counts[h], 1u));\n' +
    '}\n';

  // Soma de prefixo exclusiva numa só invocação de 256 fios: cada fio soma um trecho contíguo, depois a soma dos trechos.
  var CS_SCAN = SIM +
    '@group(0) @binding(0) var<storage, read> counts: array<u32>;\n' +
    '@group(0) @binding(1) var<storage, read_write> start: array<u32>;\n' +
    '@group(0) @binding(2) var<uniform> U: Sim;\n' +
    'var<workgroup> part: array<u32, 256>;\n' +
    '@compute @workgroup_size(256) fn main(@builtin(local_invocation_id) l: vec3<u32>) {\n' +
    '  let size = U.mask + 1u; let per = size / 256u; let b = l.x * per;\n' +
    '  var s = 0u; for (var k = 0u; k < per; k++) { s += counts[b + k]; }\n' +
    '  part[l.x] = s; workgroupBarrier();\n' +
    '  for (var off = 1u; off < 256u; off = off * 2u) {\n' +
    '    var v = 0u; if (l.x >= off) { v = part[l.x - off]; }\n' +
    '    workgroupBarrier(); part[l.x] += v; workgroupBarrier();\n' +
    '  }\n' +
    '  var acc = part[l.x] - s;\n' +
    '  for (var k = 0u; k < per; k++) { start[b + k] = acc; acc += counts[b + k]; }\n' +
    '  if (l.x == 255u) { start[size] = acc; }\n' +
    '}\n';

  var CS_SCATTER = SIM +
    '@group(0) @binding(0) var<storage, read> slot: array<vec2<u32>>;\n' +
    '@group(0) @binding(1) var<storage, read> start: array<u32>;\n' +
    '@group(0) @binding(2) var<storage, read_write> sorted: array<u32>;\n' +
    '@group(0) @binding(3) var<uniform> U: Sim;\n' +
    '@compute @workgroup_size(' + WG + ') fn main(@builtin(global_invocation_id) g: vec3<u32>) {\n' +
    '  let i = g.x; if (i >= U.n) { return; } let s = slot[i]; sorted[start[s.x] + s.y] = i;\n' +
    '}\n';

  // Mesmas contas do `step()` do memoria.js: repulsão só dentro do corte (uma célula), molas dos links, sem campo distante.
  var CS_FORCES = SIM + HASH_FN +
    '@group(0) @binding(0) var<storage, read> pos: array<vec4<f32>>;\n' +
    '@group(0) @binding(1) var<storage, read_write> vel: array<vec4<f32>>;\n' +
    '@group(0) @binding(2) var<storage, read> adjOff: array<u32>;\n' +
    '@group(0) @binding(3) var<storage, read> adjIdx: array<u32>;\n' +
    '@group(0) @binding(4) var<storage, read> start: array<u32>;\n' +
    '@group(0) @binding(5) var<storage, read> sorted: array<u32>;\n' +
    '@group(0) @binding(6) var<uniform> U: Sim;\n' +
    '@compute @workgroup_size(' + WG + ') fn main(@builtin(global_invocation_id) g: vec3<u32>) {\n' +
    '  let i = g.x; if (i >= U.n) { return; }\n' +
    '  let p = pos[i].xyz; var v = vel[i].xyz; let c = cellOf(p, U.cell); let cut2 = U.cell * U.cell;\n' +
    '  var seen: array<u32, 27>; var ns = 0u;\n' +
    '  for (var dx = -1; dx <= 1; dx++) { for (var dy = -1; dy <= 1; dy++) { for (var dz = -1; dz <= 1; dz++) {\n' +
    '    let h = hashOf(c + vec3<i32>(dx, dy, dz), U.mask);\n' +
    '    var dup = false; for (var k = 0u; k < ns; k++) { if (seen[k] == h) { dup = true; } }\n' +
    '    if (dup) { continue; } seen[ns] = h; ns++;\n' +
    '    for (var q = start[h]; q < start[h + 1u]; q++) {\n' +
    '      let j = sorted[q]; if (j == i) { continue; }\n' +
    '      let e = p - pos[j].xyz; let d2 = dot(e, e) + 40.0; if (d2 > cut2) { continue; }\n' +
    '      let f = min(7.0, 2600.0 * U.chg / d2) * U.alpha; v += e / sqrt(d2) * f;\n' +
    '    }\n' +
    '  } } }\n' +
    '  for (var q = adjOff[i]; q < adjOff[i + 1u]; q++) {\n' +
    '    let u = pos[adjIdx[q]].xyz - p; let dl = length(u) + 0.01;\n' +
    '    v += u * ((dl - 46.0 * U.distS) / dl * 0.035 * U.linkS * U.alpha);\n' +
    '  }\n' +
    '  vel[i] = vec4<f32>(v, 0.0);\n' +
    '}\n';

  var CS_INTEGRATE = SIM +
    '@group(0) @binding(0) var<storage, read_write> pos: array<vec4<f32>>;\n' +
    '@group(0) @binding(1) var<storage, read_write> vel: array<vec4<f32>>;\n' +
    '@group(0) @binding(2) var<uniform> U: Sim;\n' +
    '@compute @workgroup_size(' + WG + ') fn main(@builtin(global_invocation_id) g: vec3<u32>) {\n' +
    '  let i = g.x; if (i >= U.n) { return; }\n' +
    '  var p = pos[i]; var v = vel[i].xyz;\n' +
    '  let r = length(p.xyz) + 0.01; let want = U.R * p.w;\n' + // p.w: fração do raio da esfera desta nota
    '  v -= p.xyz * ((r - want) / r * 0.22 * max(U.alpha, 0.3));\n' +
    '  let sp = length(v); if (sp > 14.0) { v *= 14.0 / sp; }\n' +
    '  pos[i] = vec4<f32>(p.xyz + v, p.w); vel[i] = vec4<f32>(v * 0.82, 0.0);\n' +
    '}\n';

  // ---- WGSL: desenho ----
  var VIEW =
    'struct View { size: vec2<f32>, centre: vec2<f32>, rot: vec2<f32>, pitch: vec2<f32>, k: f32, k0: f32, zmin: f32, zr: f32,\n' +
    '  fv: f32, dim: f32, dpr: f32, focal: f32, edge: vec4<f32> };\n' +
    '@group(0) @binding(0) var<uniform> V: View;\n' +
    '@group(0) @binding(1) var<storage, read> pos: array<vec4<f32>>;\n' +
    '@group(0) @binding(2) var<storage, read> style: array<u32>;\n' +
    // mesma projeção do `project()` do memoria.js: x=tela, y=tela, z=profundidade, w=escala da perspectiva
    'fn project(p: vec3<f32>) -> vec4<f32> {\n' +
    '  let x1 = p.x * V.rot.x + p.z * V.rot.y; let z1 = -p.x * V.rot.y + p.z * V.rot.x;\n' +
    '  let y2 = p.y * V.pitch.x - z1 * V.pitch.y; let z2 = p.y * V.pitch.y + z1 * V.pitch.x;\n' +
    '  let s = V.focal / max(V.focal + z2 * 0.9, 1.0);\n' +
    '  return vec4<f32>(V.centre + vec2<f32>(x1, y2) * s * V.k, z2, s);\n' +
    '}\n' +
    'fn clip(sp: vec2<f32>) -> vec4<f32> { return vec4<f32>(sp.x / V.size.x * 2.0 - 1.0, 1.0 - sp.y / V.size.y * 2.0, 0.0, 1.0); }\n';

  var RS_EDGES = VIEW +
    '@group(0) @binding(3) var<storage, read> edges: array<u32>;\n' +
    '@vertex fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {\n' +
    '  let e = vi / 2u; let a = edges[e * 2u]; let b = edges[e * 2u + 1u];\n' +
    '  if ((style[a] & style[b] & 1u) == 0u) { return vec4<f32>(2.0, 2.0, 0.0, 1.0); }\n' +
    '  let n = select(a, b, (vi & 1u) == 1u);\n' +
    '  return clip(project(pos[n].xyz).xy);\n' +
    '}\n' +
    '@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(V.edge.rgb * V.edge.a, V.edge.a); }\n';

  // Estrela: brilho em três camadas, disco, miolo branco, cruz fina e anel da seleção, como no canvas 2D.
  var RS_NODES = VIEW +
    '@group(0) @binding(3) var<storage, read> order: array<u32>;\n' +
    'struct Out { @builtin(position) p: vec4<f32>, @location(0) off: vec2<f32>, @location(1) @interpolate(flat) col: vec4<f32>,\n' +
    '  @location(2) @interpolate(flat) geo: vec4<f32>, @location(3) @interpolate(flat) flags: u32 };\n' +
    'const PAL = array<vec3<f32>, 7>(vec3<f32>(111.0, 179.0, 192.0), vec3<f32>(217.0, 143.0, 106.0), vec3<f32>(159.0, 178.0, 234.0),\n' +
    '  vec3<f32>(130.0, 207.0, 166.0), vec3<f32>(167.0, 171.0, 182.0), vec3<f32>(231.0, 150.0, 191.0), vec3<f32>(106.0, 110.0, 120.0));\n' +
    '@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> Out {\n' +
    '  var o: Out; let n = order[ii]; let st = style[n]; o.flags = st;\n' +
    '  if ((st & 1u) == 0u) { o.p = vec4<f32>(2.0, 2.0, 0.0, 1.0); return o; }\n' +
    '  let pr = project(pos[n].xyz); let t = min((st >> 8u) & 7u, 6u);\n' +
    '  let depth = clamp((pr.z - V.zmin) / V.zr, 0.0, 1.0); let br = 1.0 - 0.52 * depth;\n' +
    '  var pal = PAL; let c = pal[t]; let tc = (c + (vec3<f32>(150.0, 170.0, 230.0) - c) * depth * 0.25) / 255.0;\n' +
    '  let base = select(select(2.2, 3.1, t == 2u), 4.6, t < 2u); let kr = V.k / V.k0;\n' +
    '  let rr = base * pr.w * V.k0 * 0.5 * (0.5 + 0.5 * min(2.2, sqrt(kr))) * sqrt(max(kr, 1.0)) * 1.9;\n' +
    '  let on = (st & 2u) != 0u; let star = (st & 4u) != 0u; let isf = (st & 8u) != 0u; let ring = (st & 16u) != 0u;\n' +
    '  let nr = rr * select(1.0, 1.28, isf);\n' +
    '  var ext = nr; if (on && star) { ext = max(ext, rr * 4.2 * select(1.0, 1.25, isf)); if (nr > 3.0) { ext = max(ext, nr * select(3.6, 5.0, isf)); } }\n' +
    '  if (ring || (st & 32u) != 0u) { ext = max(ext, nr + 4.0); } ext += 1.5;\n' +
    '  let corner = vec2<f32>(f32(vi & 1u) * 2.0 - 1.0, f32((vi >> 1u) & 1u) * 2.0 - 1.0) * ext;\n' +
    '  o.p = clip(pr.xy + corner); o.off = corner;\n' +
    '  o.col = vec4<f32>(tc, br); o.geo = vec4<f32>(rr, nr, 0.0, 0.0);\n' +
    '  return o;\n' +
    '}\n' +
    // cobertura de um pixel (caixa de 1 px do dispositivo) sobre a faixa [lo, hi]
    'fn cov(x: f32, lo: f32, hi: f32) -> f32 { let h = 0.5 / V.dpr; return clamp((min(x + h, hi) - max(x - h, lo)) * V.dpr, 0.0, 1.0); }\n' +
    'fn over(dst: vec4<f32>, rgb: vec3<f32>, a: f32) -> vec4<f32> { return vec4<f32>(rgb * a, a) + dst * (1.0 - a); }\n' +
    '@fragment fn fs(i: Out) -> @location(0) vec4<f32> {\n' +
    '  let st = i.flags; let on = (st & 2u) != 0u; let star = (st & 4u) != 0u; let isf = (st & 8u) != 0u; let ring = (st & 16u) != 0u;\n' +
    '  let d = length(i.off); let tc = i.col.rgb; let br = i.col.a; let rr = i.geo.x; let nr = i.geo.y;\n' +
    '  var o = vec4<f32>(0.0);\n' +
    '  if (on && star) {\n' +
    '    let gk = select(0.62, 1.0, isf) * br * 1.4; let gs = select(1.0, 1.25, isf);\n' +
    '    o = over(o, tc, 0.045 * gk * cov(d, -1e6, rr * 4.2 * gs));\n' +
    '    o = over(o, tc, 0.085 * gk * cov(d, -1e6, rr * 2.7 * gs));\n' +
    '    o = over(o, tc, 0.16 * gk * cov(d, -1e6, rr * 1.7 * gs));\n' +
    '  }\n' +
    '  let fill = 0.97 * max(0.55, br);\n' +
    '  let offA = select(fill * (1.0 - V.fv) + 0.12 * V.fv, 0.12, V.dim > 0.5);\n' +
    '  o = over(o, tc, select(offA, fill, on) * cov(d, -1e6, nr));\n' +
    '  if (on) {\n' +
    '    o = over(o, vec3<f32>(1.0), 0.55 * br * cov(d, -1e6, nr * 0.46));\n' +
    '    if (star && nr > 3.0) {\n' +
    '      let L = nr * select(3.6, 5.0, isf); let ax = abs(i.off);\n' +
    '      let h = cov(ax.y, -0.3, 0.3) * cov(ax.x, -1e6, L); let v = cov(ax.x, -0.3, 0.3) * cov(ax.y, -1e6, L);\n' +
    '      o = over(o, vec3<f32>(1.0), 0.3 * br * max(h, v));\n' +
    '    }\n' +
    '  }\n' +
    // anel fino da nota que nasceu no dia da linha do tempo (F16.05), por baixo do anel da seleção
  '  if ((st & 32u) != 0u) { let R2 = nr + 2.6; o = over(o, vec3<f32>(232.0, 236.0, 244.0) / 255.0, 0.5 * max(0.6, br) * cov(d, R2 - 0.45, R2 + 0.45)); }\n' +
  '  if (ring) { let R = nr + 3.2; o = over(o, vec3<f32>(240.0, 243.0, 248.0) / 255.0, 0.9 * cov(d, R - 0.65, R + 0.65)); }\n' +
    '  if (o.a < 0.002) { discard; }\n' +
    '  return o;\n' +
    '}\n';

  function wanted() {
    if (!navigator.gpu) return false;
    if (window.ORION_GRAFO_CPU) return false;
    try { if (localStorage.getItem(KEY) === '0') return false; } catch (e) { /* sem armazenamento: segue o automático */ }
    return true;
  }
  function setWanted(v) { try { localStorage.setItem(KEY, v ? '1' : '0'); } catch (e) { /* ignora */ } }
  function pow2(n) { var p = 1024; while (p < n && p < 262144) p *= 2; return p; }

  // g: { nodes, links, adj, gfac } do OrionMemoria. top: o canvas 2D (fica por cima com os rótulos).
  async function create(top, g, onLost) {
    if (!wanted()) throw new Error('WebGPU indisponível ou desligado');
    var adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
    if (!adapter) throw new Error('sem adaptador WebGPU');
    // Adaptador por software (SwiftShader/WARP) é mais lento que o canvas 2D: fica no processador.
    var info = adapter.info || {};
    var soft = adapter.isFallbackAdapter || info.isFallbackAdapter || /swiftshader|llvmpipe|basic render|warp/i.test((info.architecture || '') + ' ' + (info.description || '') + ' ' + (info.device || ''));
    if (soft && !window.ORION_GRAFO_GPU_SOFTWARE) throw new Error('adaptador WebGPU por software');
    var device = await adapter.requestDevice();
    var failed = false;
    function fail(why) { if (failed) return; failed = true; try { onLost(why); } catch (e) { /* nada */ } }
    device.lost.then(function (i) { fail('dispositivo perdido: ' + (i && i.message || '')); });
    device.onuncapturederror = function (e) { fail('erro WebGPU: ' + (e.error && e.error.message || e)); };

    var N = g.nodes.length, E = g.links.length, HASH = pow2(Math.max(2 * N, 1024));
    var SU = GPUBufferUsage;
    function buf(size, usage, data) {
      var b = device.createBuffer({ size: Math.max(16, (size + 3) & ~3), usage: usage | SU.COPY_DST });
      if (data) device.queue.writeBuffer(b, 0, data.buffer, data.byteOffset, data.byteLength);
      return b;
    }
    // posições (xyz + fração do raio da esfera) e velocidades
    var P = new Float32Array(N * 4), Vv = new Float32Array(N * 4);
    for (var i = 0; i < N; i++) { var n = g.nodes[i]; P[i * 4] = n.x; P[i * 4 + 1] = n.y; P[i * 4 + 2] = n.z; P[i * 4 + 3] = g.gfac[i]; Vv[i * 4] = n.vx; Vv[i * 4 + 1] = n.vy; Vv[i * 4 + 2] = n.vz; }
    var off = new Uint32Array(N + 1), tot = 0;
    for (i = 0; i < N; i++) { off[i] = tot; tot += g.adj[i].length; } off[N] = tot;
    var idx = new Uint32Array(Math.max(1, tot)); for (i = 0; i < N; i++) idx.set(g.adj[i], off[i]);
    var ed = new Uint32Array(Math.max(2, E * 2)); for (i = 0; i < E; i++) { ed[i * 2] = g.links[i][0]; ed[i * 2 + 1] = g.links[i][1]; }

    var bPos = buf(N * 16, SU.STORAGE | SU.COPY_SRC, P), bVel = buf(N * 16, SU.STORAGE, Vv);
    var bOff = buf(off.byteLength, SU.STORAGE, off), bIdx = buf(idx.byteLength, SU.STORAGE, idx);
    var bCount = buf(HASH * 4, SU.STORAGE), bStart = buf((HASH + 1) * 4, SU.STORAGE), bSlot = buf(N * 8, SU.STORAGE), bSorted = buf(N * 4, SU.STORAGE);
    var bEdges = buf(ed.byteLength, SU.STORAGE, ed);
    var MAXS = 48, SLOT = 256, bSim = device.createBuffer({ size: SLOT * MAXS, usage: SU.UNIFORM | SU.COPY_DST });
    var bStyle = buf(N * 4, SU.STORAGE), bOrder = buf(N * 4, SU.STORAGE), bFocus = buf(4 * 2 * 64, SU.STORAGE), focusCap = 64;
    var bView = device.createBuffer({ size: 256, usage: SU.UNIFORM | SU.COPY_DST }), bViewF = device.createBuffer({ size: 256, usage: SU.UNIFORM | SU.COPY_DST });

    device.pushErrorScope('validation');
    function cpipe(code) { return device.createComputePipeline({ layout: 'auto', compute: { module: device.createShaderModule({ code: code }), entryPoint: 'main' } }); }
    var pClear = cpipe(CS_CLEAR), pCount = cpipe(CS_COUNT), pScan = cpipe(CS_SCAN), pScatter = cpipe(CS_SCATTER), pForces = cpipe(CS_FORCES), pInt = cpipe(CS_INTEGRATE);
    // Grupos com deslocamento dinâmico não existem no layout 'auto'; um grupo por passo, apontando para a fatia do uniforme.
    function cgroups(p, bufs) {
      var out = [];
      for (var s = 0; s < MAXS; s++) out.push(device.createBindGroup({ layout: p.getBindGroupLayout(0), entries: bufs.map(function (b, k) {
        return b === bSim ? { binding: k, resource: { buffer: bSim, offset: s * SLOT, size: 32 } } : { binding: k, resource: { buffer: b } };
      }) }));
      return out;
    }
    var gClear = cgroups(pClear, [bCount, bSim]), gCount = cgroups(pCount, [bPos, bCount, bSlot, bSim]), gScan = cgroups(pScan, [bCount, bStart, bSim]);
    var gScatter = cgroups(pScatter, [bSlot, bStart, bSorted, bSim]), gForces = cgroups(pForces, [bPos, bVel, bOff, bIdx, bStart, bSorted, bSim]), gInt = cgroups(pInt, [bPos, bVel, bSim]);

    // superfície: um canvas por baixo do 2D, mesmo tamanho, sem receber o ponteiro
    var cv = document.createElement('canvas');
    cv.className = 'g gpu'; cv.setAttribute('aria-hidden', 'true'); cv.style.pointerEvents = 'none';
    top.parentNode.insertBefore(cv, top);
    var gctx = cv.getContext('webgpu');
    if (!gctx) { cv.remove(); throw new Error('sem contexto WebGPU no canvas'); }
    var fmt = navigator.gpu.getPreferredCanvasFormat();
    gctx.configure({ device: device, format: fmt, alphaMode: 'premultiplied' });
    var blend = { color: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' }, alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' } };
    function rpipe(code, topo, bl) {
      var m = device.createShaderModule({ code: code });
      return device.createRenderPipeline({ layout: 'auto', vertex: { module: m, entryPoint: 'vs' }, fragment: { module: m, entryPoint: 'fs', targets: [{ format: fmt, blend: bl || blend }] },
        primitive: { topology: topo }, multisample: { count: 4 } });
    }
    // arestas comuns com mistura "max": onde várias se cruzam fica a mais forte, como um só traço do canvas 2D
    var maxBlend = { color: { srcFactor: 'one', dstFactor: 'one', operation: 'max' }, alpha: { srcFactor: 'one', dstFactor: 'one', operation: 'max' } };
    var pEdges = rpipe(RS_EDGES, 'line-list', maxBlend), pFocusEdges = rpipe(RS_EDGES, 'line-list'), pNodes = rpipe(RS_NODES, 'triangle-strip');
    function rgroup(p, view, extra) {
      return device.createBindGroup({ layout: p.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: view } }, { binding: 1, resource: { buffer: bPos } },
        { binding: 2, resource: { buffer: bStyle } }, { binding: 3, resource: { buffer: extra } }] });
    }
    var gEdges = rgroup(pEdges, bView, bEdges), gNodes = rgroup(pNodes, bView, bOrder), gFocus = rgroup(pFocusEdges, bViewF, bFocus);
    var err = await device.popErrorScope();
    if (err) { cv.remove(); device.destroy(); throw new Error('WGSL: ' + err.message); }

    var msaa = null, mw = 0, mh = 0;
    // Quadros na fila da placa: com mais de um esperando, o laço pula o quadro em vez de empilhar trabalho
    // (numa placa lenta a fila crescia sem fim e a leitura das posições nunca chegava).
    var pending = 0;
    function ready() { return !failed && pending < 2; }
    function track() { pending++; device.queue.onSubmittedWorkDone().then(function () { pending--; }, function () { pending--; }); }
    var simData = new ArrayBuffer(SLOT * MAXS), simU = new Uint32Array(simData), simF = new Float32Array(simData);

    // ---- física ----
    // steps: lista de { alpha, chg, distS, linkS, R } (um item por passo), com no máximo MAXS por envio.
    function simulate(steps) {
      if (failed || !steps.length) return;
      var k = Math.min(MAXS, steps.length), wg = Math.ceil(N / WG), hw = Math.ceil(HASH / WG);
      for (var s = 0; s < k; s++) {
        var b = s * SLOT / 4, p = steps[s];
        simU[b] = N; simU[b + 1] = HASH - 1; simF[b + 2] = 110; simF[b + 3] = p.alpha; simF[b + 4] = p.chg; simF[b + 5] = p.distS; simF[b + 6] = p.linkS; simF[b + 7] = p.R;
      }
      device.queue.writeBuffer(bSim, 0, simData, 0, SLOT * k);
      var enc = device.createCommandEncoder(), cp = enc.beginComputePass();
      for (s = 0; s < k; s++) {
        cp.setPipeline(pClear); cp.setBindGroup(0, gClear[s]); cp.dispatchWorkgroups(hw);
        cp.setPipeline(pCount); cp.setBindGroup(0, gCount[s]); cp.dispatchWorkgroups(wg);
        cp.setPipeline(pScan); cp.setBindGroup(0, gScan[s]); cp.dispatchWorkgroups(1);
        cp.setPipeline(pScatter); cp.setBindGroup(0, gScatter[s]); cp.dispatchWorkgroups(wg);
        cp.setPipeline(pForces); cp.setBindGroup(0, gForces[s]); cp.dispatchWorkgroups(wg);
        cp.setPipeline(pInt); cp.setBindGroup(0, gInt[s]); cp.dispatchWorkgroups(wg);
      }
      cp.end();
      device.queue.submit([enc.finish()]); track();
    }

    // ---- leitura das posições de volta (rótulos, clique, enquadrar) ----
    // Duas cópias se revezam. `sync()` espera uma leitura pedida depois dela (vale a do quadro seguinte também),
    // então nunca fica esperando enquanto o laço de quadros ocupa as duas cópias.
    var staging = [device.createBuffer({ size: N * 16, usage: SU.MAP_READ | SU.COPY_DST }), device.createBuffer({ size: N * 16, usage: SU.MAP_READ | SU.COPY_DST })];
    var busy = [false, false], seq = 0, applied = 0, waiters = [];
    function settle(err) {
      waiters = waiters.filter(function (w) { if (err) { w.rej(err); return false; } if (w.after < applied) { w.res(); return false; } return true; });
    }
    function readback() {
      if (failed) return null;
      var k = busy[0] ? (busy[1] ? -1 : 1) : 0;
      if (k < 0) return null; // as duas cópias ainda em leitura: pula este quadro
      var my = ++seq, st = staging[k]; busy[k] = true;
      var enc = device.createCommandEncoder(); enc.copyBufferToBuffer(bPos, 0, st, 0, N * 16); device.queue.submit([enc.finish()]);
      return st.mapAsync(GPUMapMode.READ).then(function () {
        var a = new Float32Array(st.getMappedRange()), ok = true;
        if (my > applied) {
          for (var i = 0; i < N * 4; i++) if (!isFinite(a[i])) { ok = false; break; }
          if (ok) { applied = my; for (i = 0; i < N; i++) { var n = g.nodes[i]; n.x = a[i * 4]; n.y = a[i * 4 + 1]; n.z = a[i * 4 + 2]; } }
        }
        st.unmap(); busy[k] = false;
        if (!ok) { settle(new Error('posição inválida')); fail('posição inválida'); } else settle(null);
      }, function (e) { busy[k] = false; settle(e); });
    }
    function kick() { if (failed) { settle(new Error('GPU parada')); return; } if (waiters.length && !readback()) setTimeout(kick, 4); }
    function sync() {
      return new Promise(function (res, rej) { waiters.push({ after: seq, res: res, rej: rej }); kick(); });
    }

    // ---- desenho ----
    var view = new Float32Array(32);
    function writeView(b, v, edge) {
      view[0] = v.W; view[1] = v.H; view[2] = v.cx; view[3] = v.cy; view[4] = Math.cos(v.rot); view[5] = Math.sin(v.rot); view[6] = Math.cos(v.pitch); view[7] = Math.sin(v.pitch);
      view[8] = v.k; view[9] = v.k0; view[10] = v.zmin; view[11] = v.zr; view[12] = v.fv; view[13] = v.dim ? 1 : 0; view[14] = v.dpr; view[15] = v.focal;
      view[16] = edge[0]; view[17] = edge[1]; view[18] = edge[2]; view[19] = edge[3];
      device.queue.writeBuffer(b, 0, view);
    }
    // v: câmera e estado; style: Uint32Array(N); order: Uint32Array(m) de trás para a frente; focus: { a, list, rgba } ou null
    function render(v, style, order, count, focus) {
      if (failed) return;
      var w = Math.max(1, Math.round(v.W * v.dpr)), h = Math.max(1, Math.round(v.H * v.dpr));
      if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
      if (!msaa || mw !== w || mh !== h) { if (msaa) msaa.destroy(); msaa = device.createTexture({ size: [w, h], sampleCount: 4, format: fmt, usage: GPUTextureUsage.RENDER_ATTACHMENT }); mw = w; mh = h; }
      device.queue.writeBuffer(bStyle, 0, style);
      if (count) device.queue.writeBuffer(bOrder, 0, order, 0, count);
      writeView(bView, v, v.edge);
      var fl = 0;
      if (focus && focus.list.length) {
        fl = focus.list.length;
        if (fl > focusCap) { bFocus.destroy(); focusCap = Math.max(fl, focusCap * 2); bFocus = buf(focusCap * 8, SU.STORAGE); gFocus = rgroup(pFocusEdges, bViewF, bFocus); }
        var fe = new Uint32Array(fl * 2); for (var i = 0; i < fl; i++) { fe[i * 2] = focus.a; fe[i * 2 + 1] = focus.list[i]; }
        device.queue.writeBuffer(bFocus, 0, fe);
        writeView(bViewF, v, focus.rgba);
      }
      var enc = device.createCommandEncoder();
      var rp = enc.beginRenderPass({ colorAttachments: [{ view: msaa.createView(), resolveTarget: gctx.getCurrentTexture().createView(), loadOp: 'clear', clearValue: { r: 0, g: 0, b: 0, a: 0 }, storeOp: 'discard' }] });
      if (E) { rp.setPipeline(pEdges); rp.setBindGroup(0, gEdges); rp.draw(E * 2); }
      if (fl) { rp.setPipeline(pFocusEdges); rp.setBindGroup(0, gFocus); rp.draw(fl * 2); }
      if (count) { rp.setPipeline(pNodes); rp.setBindGroup(0, gNodes); rp.draw(4, count); }
      rp.end();
      device.queue.submit([enc.finish()]); track();
    }

    function destroy() { failed = true; try { cv.remove(); } catch (e) { /* nada */ } try { device.destroy(); } catch (e) { /* nada */ } }
    return { ready: ready, simulate: simulate, readback: readback, sync: sync, render: render, destroy: destroy, canvas: cv, maxSteps: MAXS,
      name: (info.vendor || '') + (info.architecture ? ' ' + info.architecture : '') };
  }

  window.OrionMemoriaGpu = { wanted: wanted, setWanted: setWanted, create: create,
    shaders: { CS_CLEAR: CS_CLEAR, CS_COUNT: CS_COUNT, CS_SCAN: CS_SCAN, CS_SCATTER: CS_SCATTER, CS_FORCES: CS_FORCES, CS_INTEGRATE: CS_INTEGRATE, RS_EDGES: RS_EDGES, RS_NODES: RS_NODES } };
})();
