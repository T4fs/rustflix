/* Liquid glass for the floating controls: logo, search, settings and the dock.

   The optics (a squircle bevel that refracts by Snell's law, the split into colours, the tone mapping, the lit rim and
   the inner rims) come from liquid-rust, https://github.com/al1h3n/liquid-rust, translated from WGSL to WebGL 1. The
   library itself needs WebGPU, which the iPad 4 lacks, and a picture of what lies behind the glass. A web page cannot
   take one of itself, so `scene` redraws that strip of the page: the light, the covers and the headings.

   liquid-rust is Copyright (c) 2026 al1h3n and used under the MIT License:
   Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
   documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
   rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
   persons to whom the Software is furnished to do so, subject to the following conditions: The above copyright notice and
   this permission notice shall be included in all copies or substantial portions of the Software. THE SOFTWARE IS
   PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
   MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT
   HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
   ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE. */
RF.glass = (function () {
  /* The optics are the library's "regular" glass. Its tone pulls everything towards one dark brightness and keeps the
     colour: dark places get lighter, bright covers darker, and white labels stay readable on both. */
  var REGULAR = { bend: 0.7, depth: 30, split: 0.2, lift: 0.01, lum: 0.32, mix: 0.65, dark: 0.15, splay: 0.25, spec: 0.34, rim: 0.157, hair: 0.157, shade: 0.04, white: 0 };
  /* The open tab is a clearer, brighter lens on the bar. */
  var LENS = { bend: 0.6, depth: 16, split: 0.3, lift: 0.02, lum: 0.4, mix: 0.8, dark: 0, splay: 0.3, spec: 0.35, rim: 0.14, hair: 0.18, shade: 0, white: 0 };
  /* The page behind the glass is redrawn four times smaller, which is the first half of the blur. */
  var PAGE = '#08080a', PAD = 12, SMALL = 4, WASH_HEIGHT = 1000, WASH_SCALE = 8;
  /* With a mouse the glass follows everything that scrolls behind it. The iPad 4 has no power to spare for that, so
     there the glass keeps the light of the artwork. */
  var live = matches('(hover: hover)'), calm = matches('(prefers-reduced-motion: reduce)');
  var strips = [], pictures = {}, tiles = {}, stocked = [], wash = document.createElement('canvas'), veil = document.createElement('canvas');
  var until = 0, washUntil = 0, washOld = true, washCount = 0, epoch = 0, running = false, last = 0, frame = 0, effort = 0, made = 0, making = false;
  var pointer = { x: 0, y: 0, now: 0, goal: 0 };
  var lens = { tab: null, show: 0, left: { x: 0, v: 0 }, right: { x: 0, v: 0 }, toRight: true };

  var QUAD = 'attribute vec2 a; varying vec2 v; void main() { v = a; gl_Position = vec4(a * 2.0 - 1.0, 0.0, 1.0); }';
  /* One picture of the page, with soft edges and four taps against flicker. `place` is x, y, width, height in points. */
  var PLACE = [
    'attribute vec2 a; varying vec2 v; uniform vec4 place; uniform vec2 sheet;',
    'void main() {',
    '  vec2 rim = 4.0 / place.zw;',
    '  v = a * (1.0 + 2.0 * rim) - rim;',
    '  gl_Position = vec4((place.xy + v * place.zw) / sheet * 2.0 - 1.0, 0.0, 1.0);',
    '}'
  ].join('\n');
  var PICTURE = [
    'precision highp float; varying vec2 v; uniform vec4 place, tint; uniform sampler2D pic;',
    'void main() {',
    '  vec2 tap = 2.0 / place.zw, soft = clamp((0.5 - abs(v - 0.5)) * place.zw / 4.0 + 0.5, 0.0, 1.0);',
    '  gl_FragColor = tint * soft.x * soft.y * 0.25 * (texture2D(pic, v - tap) + texture2D(pic, v + tap)',
    '    + texture2D(pic, v + tap * vec2(1.0, -1.0)) + texture2D(pic, v + tap * vec2(-1.0, 1.0)));',
    '}'
  ].join('\n');
  /* The glass itself. Its B-spline is the second half of the blur. */
  var GLASS = [
    'precision highp float;',
    'varying vec2 v;',
    'uniform sampler2D pic;',
    'uniform vec2 view, size;',      /* canvas (px), small picture (texels) */
    'uniform vec4 map, box;',        /* px to picture: scale, shift; the glass: centre, half size (px) */
    'uniform vec4 optics, face, shine, touch;',
    'uniform vec3 more;',            /* shade, white, px per point */
    'const vec2 LIGHT = vec2(-0.5, -0.866);',
    'vec3 field(vec2 p) {',          /* distance to the pill and the direction outwards */
    '  vec2 q = p - box.xy, s = vec2(q.x < 0.0 ? -1.0 : 1.0, q.y < 0.0 ? -1.0 : 1.0);',
    '  float r = min(box.z, box.w);',
    '  vec2 w = max(abs(q) - (box.zw - r), vec2(1e-4));',
    '  float l = length(w);',
    '  return vec3(l - r, s * w / l);',
    '}',
    'vec3 frost(vec2 p) {',          /* cubic B-spline with four taps */
    '  vec2 t = (p * map.xy + map.zw) * size - 0.5, i = floor(t), f = t - i, f2 = f * f, f3 = f2 * f, e = 1.0 - f;',
    '  vec2 w0 = e * e * e / 6.0, w1 = (3.0 * f3 - 6.0 * f2 + 4.0) / 6.0, w3 = f3 / 6.0, w2 = 1.0 - w0 - w1 - w3;',
    '  vec2 g0 = w0 + w1, g1 = w2 + w3, h0 = (i - 0.5 + w1 / g0) / size, h1 = (i + 1.5 + w3 / g1) / size;',
    '  return g0.y * (g0.x * texture2D(pic, h0).rgb + g1.x * texture2D(pic, vec2(h1.x, h0.y)).rgb)',
    '    + g1.y * (g0.x * texture2D(pic, vec2(h0.x, h1.y)).rgb + g1.x * texture2D(pic, h1).rgb);',
    '}',
    'float slope(float t) { float u = 1.0 - t, c = u * u * u; return c * pow(max(1.0 - c * u, 1e-5), -0.75); }',
    'float bent(float s, float eta) { float a = atan(s); return tan(a - asin(clamp(sin(a) / eta, -1.0, 1.0))); }',
    'float phi(float x, float s) {',
    '  float c = clamp(x / (s * 1.4142135), -4.0, 4.0), e = exp(2.0 * c * (1.1283792 + 0.1003 * c * c));',
    '  return e / (e + 1.0);',
    '}',
    'float inner(vec2 p, vec2 o, float grow, float s) { return phi(field(p - o).x - grow, s); }',
    'float lum(vec3 c) { return dot(c, vec3(0.3, 0.59, 0.11)); }',
    'vec3 setLum(vec3 c, float l) {',
    '  vec3 x = c + vec3(l - lum(c));',
    '  float m = lum(x), lo = min(min(x.r, x.g), x.b), hi = max(max(x.r, x.g), x.b);',
    '  if (lo < 0.0) { x = vec3(m) + (x - vec3(m)) * m / max(m - lo, 1e-5); }',
    '  if (hi > 1.0) { x = vec3(m) + (x - vec3(m)) * (1.0 - m) / max(hi - m, 1e-5); }',
    '  return x;',
    '}',
    'void main() {',
    '  vec2 p = vec2(v.x, 1.0 - v.y) * view;',
    '  vec3 f = field(p);',
    '  float d = f.x, pt = more.z, cover = clamp(0.5 - d, 0.0, 1.0);',
    '  if (cover <= 0.0) { gl_FragColor = vec4(0.0); return; }',
    '  vec2 n = f.yz;',
    '  float t = clamp(-d / optics.y, 0.0, 1.0), s = slope(t), reach = optics.x * optics.y, split = optics.z * 0.25;',
    '  vec3 g = vec3(frost(p - n * reach * bent(s, 1.5 - split)).r, frost(p - n * reach * bent(s, 1.5)).g,',
    '    frost(p - n * reach * bent(s, 1.5 + split)).b);',
    /* tone */
    '  g = min(g + face.x, vec3(1.0));',
    '  g = mix(g, setLum(g, face.y), face.z);',
    '  g = mix(g, vec3(1.0), more.y) * (1.0 - face.w);',
    /* a thin line of light on the edge, brightest where it faces the light and on the opposite side */
    '  float facing = dot(n, LIGHT), a = pow(max(facing, 0.0), 2.0), b = pow(max(-facing, 0.0), 2.0);',
    '  float dir = facing > 0.0 ? shine.x + (1.0 - shine.x) * a : shine.x + (0.4 - shine.x) * b;',
    '  float line = exp(d / (0.25 * pt * (1.0 + shine.x)));',
    '  vec3 vivid = vec3(lum(g)) + (g - vec3(lum(g))) * 2.2;',
    '  g = mix(g, vivid * 1.45 + vec3(0.05), clamp(line * dir * shine.y * 2.5, 0.0, 1.0));',
    /* soft rims, the shade under the lit edge, and the hairlines */
    '  vec2 o = -LIGHT * 40.0 * pt, h = -LIGHT * 1.25 * pt;',
    '  g += shine.z * (inner(p, o, 40.0 * pt, 5.0 * pt) + inner(p, -o, 40.0 * pt, 5.0 * pt));',
    '  g -= more.x * inner(p, o, 40.0 * pt, 15.0 * pt);',
    '  g += shine.w * (inner(p, h, 0.0, 0.3 * pt) + inner(p, -h, 0.0, 0.3 * pt));',
    /* the glass lights up from the finger or the mouse */
    '  vec2 q = p - touch.xy;',
    '  g += 0.22 * touch.w * exp(-dot(q, q) / (touch.z * touch.z)) * (1.0 - clamp(g, 0.0, 1.0));',
    /* a trace of noise, or dark gradients would show steps */
    '  g += (fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;',
    '  gl_FragColor = vec4(clamp(g, 0.0, 1.0), 1.0) * cover * optics.w;',
    '}'
  ].join('\n');

  function matches(query) { return !!window.matchMedia && window.matchMedia(query).matches; }

  /* ---- what lies behind the glass ---- */

  /* Like object-fit: cover. `at` is the vertical position, 0 to 1. */
  function cover(c, img, x, y, w, h, at) {
    var iw = img.naturalWidth, ih = img.naturalHeight, k = Math.max(w / iw, h / ih), sw = Math.min(iw, w / k), sh = Math.min(ih, h / k);
    c.drawImage(img, (iw - sw) / 2, (ih - sh) * at, sw, sh, x, y, w, h);
  }

  function corners(c, w, h, r) {
    c.beginPath();
    c.moveTo(r, 0);
    c.arcTo(w, 0, w, h, r);
    c.arcTo(w, h, 0, h, r);
    c.arcTo(0, h, 0, 0, r);
    c.arcTo(0, 0, w, 0, r);
    c.clip();
  }

  /* All painting stays in ordinary memory: copying a canvas from one graphics context to another makes Firefox wait. */
  function pencil(canvas, w, h) {
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    return canvas.getContext('2d', { willReadFrequently: true });
  }

  function shade(c, gradient, stops, w, h) {
    var i;
    for (i = 0; i < stops.length; i += 2) { gradient.addColorStop(stops[i], 'rgba(8, 8, 10, ' + stops[i + 1] + ')'); }
    c.fillStyle = gradient;
    c.fillRect(0, 0, w, h);
  }

  function pen(canvas, w, h) {
    var cw = Math.ceil(w / WASH_SCALE), ch = h / WASH_SCALE, c = pencil(canvas, cw, ch);
    c.setTransform(cw / w, 0, 0, ch / h, 0, 0);
    return c;
  }

  function picture(url, done) {
    var img = new Image();
    img.onload = function () { done(80); };
    img.src = url;
    return img;
  }

  function address(node) {
    var url = /url\("?([^")]+)/.exec(node.style.backgroundImage);
    return url && url[1];
  }

  /* A small copy of .wash with the same layers, positions and shades as in app.css. */
  function paintWash() {
    var w = document.body.clientWidth, h = WASH_HEIGHT, c = pen(wash, w, h), kept = {}, v, g, i, url, img, glow;
    var layers = document.getElementById('wash').childNodes;
    c.globalAlpha = 1;
    c.fillStyle = PAGE;
    c.fillRect(0, 0, w, h);
    glow = window.getComputedStyle(document.documentElement).getPropertyValue('--glow');
    c.save();
    c.translate(w / 2, 0);
    c.scale(w * 0.707, h * 1.414);
    g = c.createRadialGradient(0, 0, 0, 0, 0, 1);
    g.addColorStop(0, 'rgba(' + glow + ', 0.22)');
    g.addColorStop(0.64, 'rgba(' + glow + ', 0)');
    c.fillStyle = g;
    c.fillRect(-1, 0, 2, 1);
    c.restore();
    for (i = 0; i < layers.length; i++) {
      url = address(layers[i]);
      if (!url) { continue; }
      img = kept[url] = pictures[url] || picture(url, wakeWash);
      if (!img.naturalWidth) { continue; }
      if (layers[i].className.indexOf('sharp') < 0) {
        c.globalAlpha = parseFloat(window.getComputedStyle(layers[i]).opacity);
        cover(c, img, 0, 0, w, h, 0.3);
        continue;
      }
      v = pen(veil, w, h);
      v.globalCompositeOperation = 'source-over';
      v.clearRect(0, 0, w, h);
      cover(v, img, 0, 0, w, w * 0.5625, 0.5);
      g = v.createLinearGradient(0, 0, 0, w * 0.5625);
      g.addColorStop(0.45, '#000');
      g.addColorStop(1, 'rgba(0, 0, 0, 0)');
      v.globalCompositeOperation = 'destination-in';
      v.fillStyle = g;
      v.fillRect(0, 0, w, h);
      c.globalAlpha = parseFloat(window.getComputedStyle(layers[i]).opacity);
      c.drawImage(veil, 0, 0, w, h);
    }
    pictures = kept;
    washCount += 1;
    c.globalAlpha = 1;
    shade(c, c.createLinearGradient(0, 0, 0, h), [0, 0.3, 0.4, 0.46, 0.74, 0.84, 1, 1], w, h);
    shade(c, c.createLinearGradient(0, 0, w, 0), [0, 0.62, 0.46, 0.3, 0.78, 0], w, h);
  }

  /* A half-size copy of a cover, a card or a heading, made once with its round corners. After that the graphics chip
     only moves it. At most two are made in one frame; for the others there is null until a later one. */
  function copy(node, from, at, radius) {
    var w, h, c, box, range, text, find, hit, r, what = from ? from.src : node.textContent;
    if (node.rfCopy && node.rfCopy.epoch === epoch && node.rfCopy.what === what) { return node.rfCopy; }
    if (made > 1) {
      wake(60);
      return null;
    }
    made += 1;
    forget(node);
    w = node.offsetWidth;
    h = node.offsetHeight;
    c = pencil(document.createElement('canvas'), Math.max(1, Math.round(w / 2)), Math.max(1, Math.round(h / 2)));
    node.rfCopy = { epoch: epoch, what: what, canvas: c.canvas, on: {} };
    stocked.push(node);
    c.setTransform(0.5, 0, 0, 0.5, 0, 0);
    if (from) {
      if (radius) { corners(c, w, h, radius); }
      cover(c, from, 0, 0, w, h, at);
      if (node.tagName !== 'IMG') {
        /* The blurred covers in Continue Watching and in the waiting player are dimmed in app.css. */
        c.fillStyle = 'rgba(8, 8, 10, .48)';
        c.fillRect(0, 0, w, h);
      }
      return node.rfCopy;
    }
    box = node.getBoundingClientRect();
    text = node.firstChild;
    r = window.getComputedStyle(node);
    c.font = r.fontWeight + ' ' + r.fontSize + ' ' + r.fontFamily;
    c.fillStyle = r.color;
    c.textBaseline = 'middle';
    if (text && text.nodeType === 3) {
      range = document.createRange();
      find = /\S+/g;
      while ((hit = find.exec(text.nodeValue))) {
        range.setStart(text, hit.index);
        range.setEnd(text, hit.index + hit[0].length);
        r = range.getBoundingClientRect();
        c.fillText(hit[0], r.left - box.left, r.top - box.top + r.height / 2, r.width);
      }
    }
    return node.rfCopy;
  }

  function forget(node) {
    var held = node.rfCopy;
    if (!held) { return; }
    strips.forEach(function (s) { if (held.on[s.name] && s.gl) { s.gl.deleteTexture(held.on[s.name]); } });
    node.rfCopy = null;
    stocked.splice(stocked.indexOf(node), 1);
  }

  /* Gives back the memory of everything that has left the page. */
  function tidy() {
    stocked.slice().forEach(function (node) { if (!document.body.contains(node)) { forget(node); } });
  }

  /* Where a picture sits in its frame, as object-position in app.css. */
  function height(node) { return / season /.test(' ' + node.parentNode.className + ' ') ? 0.25 : 0.5; }

  /* Makes the copies of all covers one by one before they are needed, a little at a time. */
  function stock() {
    var list, i;
    making = false;
    if (!live) { return; }
    list = document.getElementById('page').getElementsByTagName('img');
    for (i = 0; i < list.length; i++) {
      if ((!list[i].rfCopy || list[i].rfCopy.epoch !== epoch) && list[i].naturalWidth && list[i].offsetWidth) {
        made = 0;
        copy(list[i], list[i], height(list[i]), 14);
        stockSoon();
        return;
      }
    }
  }

  function stockSoon() {
    if (making) { return; }
    making = true;
    setTimeout(stock, 50);
  }

  /* Everything that may show through the glass, measured once per frame for both strips. */
  function look() {
    var seen = [], high = window.innerHeight, wide = window.innerWidth, sections = document.getElementById('page').childNodes, nodes, box, i, k;
    for (i = 0; live && i < sections.length; i++) {
      box = sections[i].getBoundingClientRect();
      if (box.bottom < 0 || box.top > high) { continue; }
      nodes = sections[i].querySelectorAll('.stage-in, .stage-msg, .bg, img, h1, h2, .btn.main');
      for (k = 0; k < nodes.length; k++) {
        box = nodes[k].getBoundingClientRect();
        if (box.width && box.right > 0 && box.left < wide && box.bottom > 0 && box.top < high && (box.top < 100 || box.bottom > high - 110)) {
          seen.push({ node: nodes[k], box: box });
        }
      }
    }
    return seen;
  }

  /* Draws one picture, given in points from the top left of the window, with a colour or strength. */
  function put(s, picture, x, y, w, h, tint) {
    var gl = s.gl, at = s.scene.at;
    gl.bindTexture(gl.TEXTURE_2D, picture);
    gl.uniform4f(at.place, x, y - s.box.top + PAD, w, h);
    gl.uniform4f(at.tint, tint[0], tint[1], tint[2], tint[3]);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  function putCopy(s, held, r, strength) {
    if (!held) { return; }
    if (!held.on[s.name]) {
      held.on[s.name] = texture(s.gl);
      upload(s.gl, held.canvas);
    }
    put(s, held.on[s.name], r.left, r.top, r.width, r.height, [strength, strength, strength, strength]);
  }

  function putNode(s, node, r) {
    var around, from;
    if (node.tagName === 'IMG') {
      if (!node.naturalWidth) { return; }
      for (around = node.parentNode; around && around.className !== 'eps'; around = around.parentNode) { }
      if (around && (r.bottom < around.getBoundingClientRect().top || r.top > around.getBoundingClientRect().bottom)) { return; }
      /* Covers further back in the deck and closed seasons are dimmed, and covers waiting for their turn are invisible. */
      around = ' ' + node.parentNode.className + ' ' + node.parentNode.parentNode.className + ' ';
      if (/ (away|gone) /.test(around)) { return; }
      putCopy(s, copy(node, node, height(node), 14), r, / c1 /.test(around) ? 0.58 : / c2 /.test(around) ? 0.34 : / season /.test(around) && !/ on /.test(around) ? 0.4 : 1);
    } else if (node.className === 'bg' || node.className === 'stage-msg') {
      from = address(node);
      if (!from) { return; }
      from = tiles[from] = tiles[from] || picture(from, wake);
      if (from.naturalWidth) { putCopy(s, copy(node, from, 0.5, node.className === 'bg' ? 18 : 0), r, 1); }
    } else if (/^H/.test(node.tagName)) {
      putCopy(s, copy(node), r, 1);
    } else {
      put(s, s.white, r.left, r.top, r.width, r.height, node.className === 'stage-in' ? [0, 0, 0, 1] : [1, 1, 1, 1]);
    }
  }

  /* The strip of the page behind the glass: the light first, then everything on top of it. */
  function scene(s, seen) {
    var gl = s.gl, top = s.box.top - PAD, bottom = s.box.bottom + PAD;
    gl.bindFramebuffer(gl.FRAMEBUFFER, s.buffer);
    gl.viewport(0, 0, s.wide, s.high);
    gl.disable(gl.SCISSOR_TEST);
    gl.clearColor(8 / 255, 8 / 255, 10 / 255, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(s.scene.program);
    gl.uniform2f(s.scene.at.sheet, s.wide * SMALL, s.high * SMALL);
    if (s.washCount !== washCount) {
      s.washCount = washCount;
      gl.bindTexture(gl.TEXTURE_2D, s.light);
      upload(gl, wash);
    }
    put(s, s.light, 0, live ? -window.pageYOffset : 0, document.body.clientWidth, WASH_HEIGHT, [1, 1, 1, 1]);
    seen.forEach(function (it) {
      if (it.box.bottom > top && it.box.top < bottom) { putNode(s, it.node, it.box); }
    });
  }

  /* ---- the glass ---- */

  function program(gl, corner, code, names) {
    var p = gl.createProgram(), spots = {};
    [[gl.VERTEX_SHADER, corner], [gl.FRAGMENT_SHADER, code]].forEach(function (part) {
      var shader = gl.createShader(part[0]);
      gl.shaderSource(shader, part[1]);
      gl.compileShader(shader);
      gl.attachShader(p, shader);
    });
    gl.bindAttribLocation(p, 0, 'a');
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) { return null; }
    names.forEach(function (name) { spots[name] = gl.getUniformLocation(p, name); });
    return { program: p, at: spots };
  }

  function texture(gl) {
    var t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    return t;
  }

  function upload(gl, from) { gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, from); }

  /* Everything that lives on the graphics chip; false where WebGL does not work. */
  function prepare(s) {
    var gl, options = { alpha: true, antialias: false, depth: false, stencil: false };
    try { gl = s.canvas.getContext('webgl', options) || s.canvas.getContext('experimental-webgl', options); } catch (e) { gl = null; }
    if (!gl) { return false; }
    s.scene = program(gl, PLACE, PICTURE, ['place', 'sheet', 'tint']);
    s.glass = program(gl, QUAD, GLASS, ['view', 'size', 'map', 'box', 'optics', 'face', 'shine', 'touch', 'more']);
    if (!s.scene || !s.glass) { return false; }
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.enable(gl.BLEND);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    s.light = texture(gl);
    s.washCount = -1;
    s.white = texture(gl);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 255, 255, 255]));
    s.small = texture(gl);
    s.buffer = gl.createFramebuffer();
    s.ratio = 0;
    s.gl = gl;
    return true;
  }

  function measure(s) {
    var gl = s.gl, ratio = Math.min(window.devicePixelRatio || 1, 2), w, h;
    s.box = s.canvas.getBoundingClientRect();
    w = Math.round(s.box.width * ratio);
    h = Math.round(s.box.height * ratio);
    if (!w || (s.ratio === ratio && s.canvas.width === w && s.canvas.height === h)) { return !!w; }
    s.ratio = ratio;
    s.canvas.width = w;
    s.canvas.height = h;
    s.wide = Math.ceil(s.box.width / SMALL);
    s.high = Math.ceil((s.box.height + 2 * PAD) / SMALL);
    gl.bindTexture(gl.TEXTURE_2D, s.small);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, s.wide, s.high, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, s.buffer);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, s.small, 0);
    return true;
  }

  /* One pill of glass; the place is in points from the top left of the strip, rounded to whole pixels for a crisp rim. */
  function pour(s, look, x, y, w, h, show) {
    var gl = s.gl, at = s.glass.at, k = s.ratio, x0 = Math.round(x * k), y0 = Math.round(y * k), x1 = Math.round((x + w) * k), y1 = Math.round((y + h) * k);
    if (x1 - x0 < 2 || show < 0.01) { return; }
    gl.scissor(x0 - 1, s.canvas.height - y1 - 1, x1 - x0 + 2, y1 - y0 + 2);
    gl.uniform4f(at.box, (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2);
    gl.uniform4f(at.optics, look.bend, look.depth * k, look.split, show);
    gl.uniform4f(at.face, look.lift, look.lum, look.mix, look.dark);
    gl.uniform4f(at.shine, look.splay, look.spec, look.rim, look.hair);
    gl.uniform3f(at.more, look.shade, look.white, k);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  function draw(s, seen) {
    var gl = s.gl, at, k, r, squeeze;
    if (!gl || !measure(s)) { return; }
    k = s.ratio;
    scene(s, seen);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, s.canvas.width, s.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.enable(gl.SCISSOR_TEST);
    gl.bindTexture(gl.TEXTURE_2D, s.small);
    gl.useProgram(s.glass.program);
    at = s.glass.at;
    gl.uniform2f(at.view, s.canvas.width, s.canvas.height);
    gl.uniform2f(at.size, s.wide, s.high);
    gl.uniform4f(at.map, 1 / k / s.wide / SMALL, 1 / k / s.high / SMALL, s.box.left / s.wide / SMALL, PAD / s.high / SMALL);
    gl.uniform4f(at.touch, (pointer.x - s.box.left) * k, (pointer.y - s.box.top) * k, 70 * k, pointer.now);
    s.nodes.forEach(function (node) {
      r = node.getBoundingClientRect();
      pour(s, REGULAR, r.left - s.box.left, r.top - s.box.top, r.width, r.height, 1);
    });
    if (s.lens && lens.tab) {
      /* The faster it travels, the flatter it gets. */
      squeeze = Math.min(6, Math.abs(lens.left.v + lens.right.v) / 700);
      pour(s, LENS, r.left - s.box.left + lens.left.x, r.top - s.box.top + lens.tab.offsetTop + squeeze / 2, lens.right.x - lens.left.x, lens.tab.offsetHeight - squeeze, lens.show);
    }
  }

  /* ---- movement ---- */

  /* A spring with Apple's duration and bounce, as in the library. */
  function spring(s, goal, seconds, bounce, dt) {
    var w = 2 * Math.PI / seconds, n = Math.ceil(dt / 0.004), h = dt / n;
    while (n > 0) {
      s.v += (w * w * (goal - s.x) - 2 * (1 - bounce) * w * s.v) * h;
      s.x += s.v * h;
      n -= 1;
    }
    if (Math.abs(goal - s.x) > 0.1 || Math.abs(s.v) > 2) { return true; }
    s.x = goal;
    s.v = 0;
    return false;
  }

  function advance(dt) {
    var moving = false, tab = lens.tab, goal, left, right;
    if (tab && tab.offsetWidth) {
      goal = / on$/.test(tab.className) ? 1 : 0;
      left = tab.offsetLeft;
      right = left + tab.offsetWidth;
      if (calm || lens.show < 0.02) {
        lens.left = { x: left, v: 0 };
        lens.right = { x: right, v: 0 };
      } else {
        /* The edge in front runs ahead and the other one follows, so the drop stretches on its way. */
        moving = spring(lens.left, left, lens.toRight ? 0.46 : 0.32, 0.2, dt);
        moving = spring(lens.right, right, lens.toRight ? 0.32 : 0.46, 0.2, dt) || moving;
      }
      lens.show += (goal - lens.show) * Math.min(1, dt * 12);
      moving = moving || Math.abs(goal - lens.show) > 0.01;
    }
    pointer.now += (pointer.goal - pointer.now) * Math.min(1, dt * (pointer.goal > pointer.now ? 14 : 5));
    return moving || Math.abs(pointer.goal - pointer.now) > 0.01;
  }

  function step(now) {
    var started = window.performance.now(), seen, moving = advance(Math.min(0.05, Math.max(0.001, (now - last) / 1000)));
    last = now;
    frame += 1;
    made = 0;
    try {
      /* While only the light fades over, a quarter of the frames is enough for the iPad. */
      if (live || moving || frame % 4 === 0 || now >= until) {
        if (washOld) {
          paintWash();
          washOld = now < washUntil;
        }
        seen = look();
        strips.forEach(function (s) { draw(s, seen); });
      }
    } catch (e) {
      plain('Glass: ' + e.message);
    }
    /* A computer that is too busy for this gets the calm glass of the iPad instead of a stuttering page. */
    if (!made) { effort += (Math.min(40, window.performance.now() - started) - effort) * 0.04; }
    if (live && effort > 13) { live = false; wakeWash(100); }
    if (strips.length && (moving || now < until)) { window.requestAnimationFrame(step); } else { running = false; }
  }

  /* Redraws for the given time; without a reason nothing is drawn at all. */
  function wake(ms) {
    var now = window.performance.now();
    until = Math.max(until, now + ms);
    if (!running && strips.length) {
      running = true;
      last = now;
      window.requestAnimationFrame(step);
    }
  }

  function wakeWash(ms) {
    washUntil = Math.max(washUntil, window.performance.now() + ms);
    washOld = true;
    wake(ms);
  }

  /* Back to the plain dark controls of the stylesheet. */
  function plain(reason) {
    strips.forEach(function (s) { s.canvas.style.display = 'none'; });
    strips = [];
    document.body.className = '';
    if (reason) { window.rfReport(reason); }
  }

  function strip(name, nodes, before) {
    var s = { canvas: RF.el('canvas.glaze.' + name, { 'aria-hidden': 'true' }), name: name, nodes: nodes, lens: name === 'low' };
    if (!prepare(s)) { return false; }
    /* The iPad takes the graphics memory away from pages in the background. */
    s.canvas.addEventListener('webglcontextlost', function (e) { e.preventDefault(); s.gl = null; document.body.className = ''; }, false);
    s.canvas.addEventListener('webglcontextrestored', function () {
      epoch += 1;
      if (prepare(s)) { document.body.className = 'glass'; wakeWash(200); }
    }, false);
    before.parentNode.insertBefore(s.canvas, before.nextSibling);
    strips.push(s);
    return true;
  }

  function follow(node) {
    function aim(goal) {
      return function (e) {
        var spot = e.touches && e.touches.length ? e.touches[0] : e;
        if (spot.clientX !== undefined) { pointer.x = spot.clientX; pointer.y = spot.clientY; }
        pointer.goal = goal;
        wake(60);
      };
    }
    if (live) {
      node.addEventListener('mousemove', aim(0.5), false);
      node.addEventListener('mouseleave', aim(0), false);
      node.addEventListener('mousedown', aim(1), false);
    }
    node.addEventListener('touchstart', aim(1), false);
    node.addEventListener('touchend', aim(0), false);
    node.addEventListener('touchcancel', aim(0), false);
  }

  return {
    start: function (bar, controls, dock) {
      if (!strip('top', controls, bar) || !strip('low', [dock], dock)) { plain(); return; }
      document.body.className = 'glass';
      controls.concat(dock).forEach(follow);
      window.addEventListener('resize', function () { epoch += 1; wakeWash(300); }, false);
      new MutationObserver(function () { wakeWash(1300); }).observe(document.getElementById('wash'), { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
      if (live) {
        window.addEventListener('scroll', function () { if (live) { wake(150); } }, true);
        document.addEventListener('load', function () { wake(60); stockSoon(); }, true);
        new MutationObserver(function () { tidy(); wake(800); }).observe(document.getElementById('page'), { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
      }
      wakeWash(1500);
    },
    /* The drop of light moves to this tab; without one it fades away. */
    select: function (tab) {
      if (tab) {
        lens.toRight = !lens.tab || tab.offsetLeft >= lens.tab.offsetLeft;
        lens.tab = tab;
      }
      wake(100);
    }
  };
}());
