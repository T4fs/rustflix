(function () {
'use strict';

/* 00-core.js */
/* Core helpers: requests, elements, storage, routing. Plain ES5, no polyfills needed on iOS 10. */
var RF = { pages: {}, settings: null };

RF.icons = {
  search: 'M10 3a7 7 0 1 0 4.3 12.5l5 5 1.7-1.7-5-5A7 7 0 0 0 10 3zm0 2.4a4.6 4.6 0 1 1 0 9.2 4.6 4.6 0 0 1 0-9.2z',
  gear: 'M19.4 13a7.6 7.6 0 0 0 0-2l2.1-1.6-2-3.5-2.5 1a7.4 7.4 0 0 0-1.7-1L15 3.3h-4L10.6 6a7.4 7.4 0 0 0-1.7 1l-2.5-1-2 3.5L6.5 11a7.6 7.6 0 0 0 0 2l-2.1 1.600 2 3.5 2.5-1a7.4 7.4 0 0 0 1.7 1l.4 2.6h4l.4-2.6a7.4 7.4 0 0 0 1.7-1l2.5 1 2-3.5zM13 15.5a3.5 3.5 0 1 1 0-7 3.5 3.5 0 0 1 0 7z',
  play: 'M6 4l14 8-14 8z',
  plus: 'M10.5 4h3v6.5H20v3h-6.5V20h-3v-6.5H4v-3h6.5z',
  check: 'M9.5 18.5L3 12l2.2-2.2 4.3 4.3 9.3-9.3L21 7z',
  left: 'M15.5 3.5L18 6l-6 6 6 6-2.5 2.5L7 12z',
  right: 'M8.5 3.5L6 6l6 6-6 6 2.5 2.5L17 12z',
  down: 'M3.5 8.5L6 6l6 6 6-6 2.5 2.5L12 17z'
};

/* Drawn as outlines, for the dock. */
RF.outlines = {
  home: 'M4 11l8-7 8 7v9h-5.5v-6h-5v6H4z',
  film: 'M4 5h16v14H4zM8 5v14M16 5v14M4 9.7h4M4 14.3h4M16 9.7h4M16 14.3h4',
  tv: 'M3.5 8h17v11h-17zM8 3.5L12 8l4-4.5',
  spark: 'M12 3.5l2.4 6.1 6.1 2.4-6.1 2.4L12 20.5l-2.4-6.1L3.5 12l6.1-2.4z',
  mark: 'M6.5 4h11v16.5L12 16.5l-5.5 4z',
  folder: 'M3.5 6h6l2 2.5h9V19h-17z',
  globe: 'M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM3.5 12h17M12 3.5c5 5 5 12 0 17M12 3.5c-5 5-5 12 0 17',
  screens: 'M3 5h13v9.5H3zM6.5 18h6M9.5 14.5V18M18 9.5h3.5V20H15v-2.5',
  pen: 'M4.5 19.5l1-4.3L16 4.7a2 2 0 0 1 2.9 0l.4.4a2 2 0 0 1 0 2.9L8.8 18.5zM14 6.7l3.3 3.3',
  people: 'M9 11.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 19.5c0-3.5 2.9-5.5 6.5-5.5s6.5 2 6.5 5.5M16 5a3.3 3.3 0 0 1 0 6.2M18 14.3c2.2.7 3.5 2.5 3.5 5.2',
  plug: 'M9 3v5M15 3v5M6.5 8h11v3.5a5.5 5.5 0 0 1-11 0zM12 17v4',
  screen: 'M3.5 5h17v11.5h-17zM10 8.3l4.5 2.5-4.5 2.5zM8.5 20h7',
  pulse: 'M3 12.5h4L9.8 6l4 13 2.7-6.5H21',
  sort: 'M7 5v14M3.5 15.5L7 19l3.5-3.5M13 6.5h7.5M13 12h5.5M13 17.5h3',
  funnel: 'M4 5h16l-6 7.5V19l-4-2v-4.5z',
  heart: 'M12 20s-7.5-4.6-7.5-10.2A4.2 4.2 0 0 1 12 7.2a4.2 4.2 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z',
  copy: 'M9 9h11v11H9zM15 9V4H4v11h5',
  key: 'M8 15.5a4 4 0 1 1 3.4-6.1L20 9.5V13h-2.5v2.5H14V13h-2.3A4 4 0 0 1 8 15.5zM7.5 11.5h.01'
};

RF.icon = function (name) {
  var ns = 'http://www.w3.org/2000/svg';
  var svg = document.createElementNS(ns, 'svg');
  var path = document.createElementNS(ns, 'path');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  path.setAttribute('d', RF.icons[name] || RF.outlines[name]);
  if (RF.outlines[name]) { svg.setAttribute('class', 'line'); }
  svg.appendChild(path);
  return svg;
};

/* el('div.card', {title: 'x', onclick: fn}, [children or text]). Text is always inserted as text, never as HTML. */
RF.el = function (spec, attrs, children) {
  var parts = spec.split('.');
  var node = document.createElement(parts[0]);
  var key, i;
  if (parts.length > 1) { node.className = parts.slice(1).join(' '); }
  for (key in attrs) {
    if (Object.prototype.hasOwnProperty.call(attrs, key) && attrs[key] !== null && attrs[key] !== undefined) {
      if (key.indexOf('on') === 0) {
        node[key] = attrs[key];
      } else if (key === 'value' || key === 'checked' || key === 'disabled') {
        node[key] = attrs[key];
      } else {
        node.setAttribute(key, attrs[key]);
      }
    }
  }
  if (children !== undefined && children !== null) {
    if (Object.prototype.toString.call(children) !== '[object Array]') { children = [children]; }
    for (i = 0; i < children.length; i++) {
      if (children[i] !== null && children[i] !== undefined && children[i] !== '') {
        node.appendChild(typeof children[i] === 'object' ? children[i] : document.createTextNode(String(children[i])));
      }
    }
  }
  return node;
};

RF.clear = function (node) {
  while (node.firstChild) { node.removeChild(node.firstChild); }
  return node;
};

RF.query = function (params) {
  var out = [], key;
  for (key in params) {
    if (Object.prototype.hasOwnProperty.call(params, key) && params[key] !== undefined && params[key] !== null && params[key] !== '') {
      out.push(encodeURIComponent(key) + '=' + encodeURIComponent(params[key]));
    }
  }
  return out.length ? '?' + out.join('&') : '';
};

/* done(error, data): error is null or {code, message}. Returns the request, so it can be aborted. */
RF.request = function (method, url, body, done) {
  var xhr = new XMLHttpRequest();
  var finished = false;
  function finish(error, data) {
    if (finished) { return; }
    finished = true;
    if (done) { done(error, data); }
  }
  xhr.open(method, url, true);
  xhr.timeout = 90000;
  if (body) { xhr.setRequestHeader('Content-Type', 'application/json'); }
  xhr.onload = function () {
    var data = null;
    if (xhr.responseText) {
      try { data = JSON.parse(xhr.responseText); } catch (e) { data = null; }
    }
    if (xhr.status >= 200 && xhr.status < 300) {
      finish(null, data);
    } else {
      /* New pages, but still the old program. */
      if (data && data.message === 'Unknown API address') { data.message = 'Rustflix has been updated. Close it on the ' + RF.machine() + ' and start it again to use this.'; }
      finish({ code: (data && data.error) || 'http', message: (data && data.message) || ('The server answered with error ' + xhr.status) });
    }
  };
  xhr.onerror = function () { finish({ code: 'offline', message: 'Rustflix cannot be reached. Is it still running on the ' + RF.machine() + '?' }); };
  xhr.ontimeout = function () { finish({ code: 'timeout', message: 'This took too long. Try again.' }); };
  xhr.onabort = function () { finished = true; };
  xhr.send(body ? JSON.stringify(body) : null);
  return xhr;
};

/* What Rustflix runs on, for texts: a PC or a phone. */
RF.machine = function () { return (RF.settings && RF.settings.machine) || 'PC'; };

RF.get = function (url, params, done) { return RF.request('GET', url + RF.query(params || {}), null, done); };
RF.post = function (url, body, done) { return RF.request('POST', url, body || {}, done); };

/* Private browsing on iOS 10 throws on every write to localStorage. */
RF.store = {
  memory: {},
  get: function (key) {
    try { return localStorage.getItem(key) || RF.store.memory[key] || ''; } catch (e) { return RF.store.memory[key] || ''; }
  },
  set: function (key, value) {
    RF.store.memory[key] = value;
    try { localStorage.setItem(key, value); } catch (e) { /* memory copy is enough */ }
  }
};

/* Tells the server which device is watching, so switching streams stops the old transcode. */
RF.client = (function () {
  var id = RF.store.get('rf-client');
  if (!id) {
    id = 'd' + Math.random().toString(36).slice(2, 12) + new Date().getTime().toString(36);
    RF.store.set('rf-client', id);
  }
  return id;
}());

RF.toast = function (text) {
  var box = document.getElementById('toast');
  RF.clear(box).appendChild(document.createTextNode(text));
  box.className = 'toast on';
  clearTimeout(RF.toastTimer);
  RF.toastTimer = setTimeout(function () { box.className = 'toast'; }, 3200);
};

RF.time = function (seconds) {
  var s = Math.max(0, Math.floor(seconds || 0));
  var h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  var two = function (n) { return n < 10 ? '0' + n : String(n); };
  return (h ? h + ':' + two(m) : String(m)) + ':' + two(s % 60);
};

RF.typeName = function (type) {
  return type === 'movie' ? 'Movie' : type === 'anime' ? 'Anime' : 'TV';
};

RF.watchPath = function (source, item) {
  return '/watch/' + encodeURIComponent(source) + '/' + encodeURIComponent(item);
};

/* ---- routing: real paths with pushState, so Back works ---- */

RF.parsePath = function () {
  var parts = location.pathname.split('/').slice(1);
  var params = {}, pairs = location.search.slice(1).split('&'), i, kv;
  for (i = 0; i < pairs.length; i++) {
    kv = pairs[i].split('=');
    if (kv[0]) { params[decodeURIComponent(kv[0])] = decodeURIComponent((kv[1] || '').replace(/\+/g, ' ')); }
  }
  for (i = 0; i < parts.length; i++) {
    try { parts[i] = decodeURIComponent(parts[i]); } catch (e) { /* keep as typed */ }
  }
  return { name: parts[0] || 'home', parts: parts, params: params };
};

RF.leave = null;

RF.render = function () {
  var route = RF.parsePath();
  if (RF.askWho() && route.name !== 'profiles') {
    history.replaceState(history.state, '', '/profiles' + RF.query({ to: location.pathname + location.search }));
    route = RF.parsePath();
  }
  var page = RF.pages[route.name] || RF.pages.home;
  var root = document.getElementById('page');
  if (RF.leave) { RF.leave(); RF.leave = null; }
  /* Late answers of the previous page compare this number and stop. */
  RF.visit = (RF.visit || 0) + 1;
  RF.clear(root);
  root.className = 'page';
  document.body.setAttribute('data-page', page === RF.pages.home ? 'home' : route.name);
  document.title = 'Rustflix';
  RF.light('');
  RF.nav(route);
  window.scrollTo(0, 0);
  page(root, route);
};

/* Wraps a callback so it only runs while the page that asked is still open. */
RF.live = function (fn) {
  var visit = RF.visit;
  return function () {
    if (visit === RF.visit) { fn.apply(null, arguments); }
  };
};

/* Every entry of the history knows how many pages of Rustflix lie before it. */
RF.depth = function () { return (history.state && history.state.depth) || 0; };

RF.go = function (path, replace) {
  if (replace) { history.replaceState(history.state, '', path); } else { history.pushState({ depth: RF.depth() + 1 }, '', path); }
  RF.render();
};

RF.back = function () {
  if (RF.depth()) { history.back(); } else { RF.go('/', true); }
};

RF.link = function (spec, path, attrs, children) {
  var a = RF.el(spec, attrs || {}, children);
  a.setAttribute('href', path);
  a.onclick = function (e) {
    if (e.ctrlKey || e.metaKey || e.shiftKey) { return true; }
    e.preventDefault();
    RF.go(path);
    return false;
  };
  return a;
};

/* 05-light.js */
/* The light in the room: a page glows in the colours of the title it shows, and the controls take on that colour. */

/* The same picture in another width. The server knows 64 (a blurred wash of colour), 160, 360, 480, 640 and 1280. */
RF.sized = function (url, width) {
  if (!url) { return ''; }
  if (/[?&]w=\d+/.test(url)) { return url.replace(/([?&]w=)\d+/, '$1' + width); }
  return url + (url.indexOf('?') < 0 ? '?' : '&') + 'w=' + width;
};

/* The strongest hue of a picture (0-360), or null when it is close to black and white. */
RF.hueOf = function (img) {
  var size = 16, bins = [], sum = 0, best = 0, canvas = document.createElement('canvas'), i, px, max, min, hue;
  canvas.width = size;
  canvas.height = size;
  try {
    px = canvas.getContext('2d');
    px.drawImage(img, 0, 0, size, size);
    px = px.getImageData(0, 0, size, size).data;
  } catch (e) {
    return null;
  }
  for (i = 0; i < 24; i++) { bins.push(0); }
  for (i = 0; i < px.length; i += 4) {
    max = Math.max(px[i], px[i + 1], px[i + 2]);
    min = Math.min(px[i], px[i + 1], px[i + 2]);
    if (max === min) { continue; }
    if (max === px[i]) { hue = ((px[i + 1] - px[i + 2]) / (max - min) + 6) % 6; }
    else if (max === px[i + 1]) { hue = (px[i + 2] - px[i]) / (max - min) + 2; }
    else { hue = (px[i] - px[i + 1]) / (max - min) + 4; }
    bins[Math.floor(hue * 4) % 24] += (max - min) * (max - min);
    sum += (max - min) / 255;
  }
  if (sum / (size * size) < 0.06) { return null; }
  /* Skin and wood would turn half of all covers orange, so the other colours get a head start. */
  bins[1] *= 0.3;
  bins[2] *= 0.3;
  for (i = 1; i < 24; i++) { if (bins[i] > bins[best]) { best = i; } }
  /* What is still orange becomes gold, and tomato becomes rose. */
  return best === 0 ? 350 : best < 3 ? 46 : best * 15 + 7.5;
};

/* A bright, clear tone of a hue as "r, g, b", always light enough to read on black. */
RF.tone = function (hue) {
  var light = 0.53, rgb, shine;
  function part(n) {
    var k = (n + (hue + 360) % 360 / 30) % 12;
    return Math.round(255 * (light - 0.72 * Math.min(light, 1 - light) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  }
  do {
    light += 0.03;
    rgb = [part(0), part(8), part(4)];
    shine = 0.2126 * Math.pow(rgb[0] / 255, 2.2) + 0.7152 * Math.pow(rgb[1] / 255, 2.2) + 0.0722 * Math.pow(rgb[2] / 255, 2.2);
  } while (shine < 0.24 && light < 0.86);
  return rgb.join(', ');
};

/* Sets the two accent colours. Without a hue, the ones from the stylesheet return. */
RF.accent = function (hue) {
  var style = document.documentElement.style, second;
  if (hue === null) {
    style.removeProperty('--glow');
    style.removeProperty('--glow2');
    return;
  }
  /* A neighbour on the colour wheel, on the side away from orange. */
  second = hue > 300 ? hue - 44 : hue < 90 ? hue + 14 : hue + 40;
  style.setProperty('--glow', RF.tone(hue));
  style.setProperty('--glow2', RF.tone(second));
};

/* Lights the page with a picture; '' turns it back to the plain default. `scene` is an optional wide picture that is
   shown sharp on top of the wash. */
RF.light = function (url, scene) {
  var wash = document.getElementById('wash'), img;
  function put(address, name) {
    var layer = RF.el('i' + name);
    layer.style.backgroundImage = 'url("' + address + '")';
    wash.appendChild(layer);
    /* Measuring makes the browser draw the invisible state first, so the layer fades in. */
    layer.getBoundingClientRect();
    layer.className += ' on';
    return layer;
  }
  function sweep(keep) {
    var old = [], i;
    for (i = 0; i < wash.childNodes.length; i++) { if (keep.indexOf(wash.childNodes[i]) < 0) { old.push(wash.childNodes[i]); } }
    setTimeout(function () {
      for (i = 0; i < old.length; i++) { if (old[i].parentNode) { wash.removeChild(old[i]); } }
    }, 1200);
    return old;
  }
  if (url === RF.lit) { return; }
  RF.lit = url;
  if (!url) {
    sweep([]).forEach(function (layer) { layer.className = layer.className.replace(' on', ''); });
    RF.accent(null);
    return;
  }
  img = new Image();
  img.onload = function () {
    var layer, wide;
    if (RF.lit !== url) { return; }
    layer = put(img.src, '');
    sweep([layer]);
    RF.accent(RF.hueOf(img));
    if (!scene) { return; }
    wide = new Image();
    wide.onload = function () {
      /* Many sites hand out the small cover as their wide picture; stretched over the page it would only be a blur. */
      if (RF.lit === url && wide.naturalWidth >= 700 && wide.naturalWidth > wide.naturalHeight * 1.2) { put(wide.src, '.sharp'); }
    };
    wide.src = scene;
  };
  img.src = RF.sized(url, 64);
};

/* 06-glass.js */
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

/* 10-parts.js */
/* Pieces shared by several pages: navigation bar, cards, shelves, states. */

/* draw('0 0 24 24', 'name', [['path', {d: '...'}], ...]) */
RF.draw = function (box, name, parts) {
  var ns = 'http://www.w3.org/2000/svg', svg = document.createElementNS(ns, 'svg'), i, key, part;
  svg.setAttribute('viewBox', box);
  svg.setAttribute('aria-hidden', 'true');
  if (name) { svg.setAttribute('class', name); }
  for (i = 0; i < parts.length; i++) {
    part = document.createElementNS(ns, parts[i][0]);
    for (key in parts[i][1]) { if (Object.prototype.hasOwnProperty.call(parts[i][1], key)) { part.setAttribute(key, parts[i][1][key]); } }
    svg.appendChild(part);
  }
  return svg;
};

RF.nav = function (route) {
  var bar = document.getElementById('nav');
  var tabs = [['/', 'Home', 'home', 'home'], ['/movies', 'Movies', 'movies', 'film'], ['/tv', 'TV Shows', 'tv', 'tv'], ['/anime', 'Anime', 'anime', 'spark'], ['/my-list', 'My List', 'my-list', 'mark']];
  var i, on = null;
  if (!bar.firstChild) {
    bar.appendChild(RF.link('a.brand', '/', { 'aria-label': 'Rustflix home' }, [RF.el('i.logo'), RF.el('span', null, 'Rustflix')]));
    /* The dock floats at the bottom, in reach of both thumbs. */
    RF.tabBar = RF.el('nav.dock', { 'aria-label': 'Main' });
    document.body.appendChild(RF.tabBar);
    /* Shown on the page of a title; in its own window Rustflix has no Back button from the browser. */
    RF.backButton = RF.el('button.back', { type: 'button', 'aria-label': 'Back', onclick: RF.back }, RF.icon('left'));
    bar.appendChild(RF.backButton);
    RF.searchBox = RF.el('input', { type: 'search', placeholder: window.innerWidth > 600 ? 'What do you want to watch?' : 'Search', 'aria-label': 'Search all sources', autocorrect: 'off', autocapitalize: 'off', autocomplete: 'off', spellcheck: 'false' });
    RF.searchBox.oninput = function () {
      clearTimeout(RF.searchTimer);
      RF.searchTimer = setTimeout(RF.searchNow, 400);
    };
    RF.searchForm = RF.el('form.search', { action: '/search', role: 'search' }, [RF.draw('0 0 24 24', 'line', [['circle', { cx: 10.8, cy: 10.8, r: 6.3 }], ['path', { d: 'M15.5 15.5L20 20' }]]), RF.searchBox]);
    RF.searchForm.onsubmit = function (e) {
      e.preventDefault();
      clearTimeout(RF.searchTimer);
      RF.searchNow();
      RF.searchBox.blur();
    };
    bar.appendChild(RF.searchForm);
    RF.gear = RF.link('a.gear', '/settings', { 'aria-label': 'Settings' }, [RF.draw('0 0 24 24', 'line', [['path', { d: 'M10.2 5.4L10.6 2.9A9.2 9.2 0 0 1 13.4 2.9L13.8 5.4A6.8 6.8 0 0 1 15.4 6.1L17.4 4.6A9.2 9.2 0 0 1 19.4 6.6L17.9 8.6A6.8 6.8 0 0 1 18.6 10.2L21.1 10.6A9.2 9.2 0 0 1 21.1 13.4L18.6 13.8A6.8 6.8 0 0 1 17.9 15.4L19.4 17.4A9.2 9.2 0 0 1 17.4 19.4L15.4 17.9A6.8 6.8 0 0 1 13.8 18.6L13.4 21.1A9.2 9.2 0 0 1 10.6 21.1L10.2 18.6A6.8 6.8 0 0 1 8.6 17.9L6.6 19.4A9.2 9.2 0 0 1 4.6 17.4L6.1 15.4A6.8 6.8 0 0 1 5.4 13.8L2.9 13.4A9.2 9.2 0 0 1 2.9 10.6L5.4 10.2A6.8 6.8 0 0 1 6.1 8.6L4.6 6.6A9.2 9.2 0 0 1 6.6 4.6L8.6 6.1A6.8 6.8 0 0 1 10.2 5.4z' }], ['circle', { cx: 12, cy: 12, r: 2.9 }]])]);
    bar.appendChild(RF.gear);
    /* The face of whoever is watching leads to the others. */
    RF.meLink = RF.link('a.me', '/profiles', { 'aria-label': 'Change profile' }, []);
    bar.appendChild(RF.meLink);
    RF.dockTabs = tabs.map(function (tab) {
      return RF.tabBar.appendChild(RF.link('a.tab', tab[0], {}, [RF.icon(tab[3]), RF.el('span', null, tab[1])]));
    });
  }
  /* The pages that ask something hide both bars, so they need not wait for the glass. */
  if (!RF.glazed && route.name !== 'profiles' && route.name !== 'start') {
    RF.glazed = true;
    RF.glass.start(bar, [bar.firstChild, RF.backButton, RF.searchForm, RF.gear], RF.tabBar);
  }
  /* On the watch page it would cover the playback buttons; the logo leads home from there. */
  RF.tabBar.className = route.name === 'watch' ? 'dock hidden' : 'dock';
  for (i = 0; i < tabs.length; i++) {
    RF.dockTabs[i].className = tabs[i][2] === route.name ? 'tab on' : 'tab';
    if (tabs[i][2] === route.name) { RF.dockTabs[i].setAttribute('aria-current', 'page'); on = RF.dockTabs[i]; } else { RF.dockTabs[i].removeAttribute('aria-current'); }
  }
  RF.meLink.className = RF.me ? 'me' : 'me hidden';
  if (RF.me && RF.meLink.getAttribute('data-face') !== RF.me.avatar) {
    RF.meLink.setAttribute('data-face', RF.me.avatar);
    RF.clear(RF.meLink).appendChild(RF.face(RF.me.avatar));
  }
  if (RF.me) { RF.meLink.setAttribute('title', RF.me.name); }
  RF.glass.select(on);
  RF.gear.className = route.name === 'settings' ? 'gear on' : 'gear';
  if (route.name !== 'search' && document.activeElement !== RF.searchBox) { RF.searchBox.value = ''; }
};

RF.searchNow = function () {
  var text = RF.searchBox.value.replace(/^\s+|\s+$/g, '');
  var here = RF.parsePath().name === 'search';
  if (text.length < 2) { return; }
  /* While typing, replace the address, so Back leaves the search in one step. */
  RF.go('/search' + RF.query({ q: text }), here);
};

RF.loading = function (text) {
  return RF.el('div.empty', { role: 'status' }, [RF.el('div.spin'), text || 'Loading']);
};

RF.failure = function (error, retry) {
  var box = RF.el('div.empty', { role: 'alert' }, [RF.el('p', { style: 'margin-bottom:16px' }, error.message)]);
  if (retry) { box.appendChild(RF.el('button.btn', { type: 'button', onclick: retry }, 'Try again')); }
  return box;
};

/* Grey shapes in the place of what is still loading. */
RF.ghost = function (kind) {
  var i, row = RF.el(kind === 'grid' ? 'div.grid' : 'div.row');
  for (i = 0; i < (kind === 'grid' ? 14 : 10); i++) { row.appendChild(RF.el('span.card', null, RF.el('span.art'))); }
  return RF.el('div.ghost', { role: 'status', 'aria-label': 'Loading' }, [
    kind === 'home' ? RF.el('div.ghost-hero', null, [RF.el('b'), RF.el('b'), RF.el('b')]) : null, row
  ]);
};

/* A picture that falls back to the title when it cannot be loaded. */
RF.picture = function (url, title) {
  var art = RF.el('span.art'), img = null;
  function blank() {
    if (img) { art.removeChild(img); }
    art.insertBefore(RF.el('span.blank', null, title), art.firstChild);
  }
  if (url) {
    img = RF.el('img', { src: url, alt: '', onerror: blank });
    art.appendChild(img);
  } else {
    blank();
  }
  return art;
};

RF.star = function (rating, spec) { return RF.el(spec, null, [RF.el('i', null, '★'), rating]); };

/* Rating, type, year and source in one line; `first` comes before them. */
RF.facts = function (c, first) {
  return RF.el('div.facts', null, [
    first ? RF.el('b', null, first) : null, c.rating ? RF.star(c.rating, 'span.rate') : null, RF.el('span', null, RF.typeName(c.media_type)),
    c.year ? RF.el('span', null, c.year) : null, c.badge ? RF.el('span', null, c.badge) : null, c.source_name ? RF.el('span.from', null, c.source_name) : null
  ]);
};

/* `rank` puts a large number beside the cover. */
RF.card = function (c, showSource, rank) {
  var art = RF.picture(c.poster, c.title), facts = c.fit ? [RF.el('em.fit', null, c.fit + '% match')] : [RF.typeName(c.media_type)];
  if (c.year) { facts.push(c.year); }
  if (showSource && c.source_name) { facts.push(c.source_name); }
  /* Text and elements with a dot between them. */
  facts = facts.reduce(function (list, f) { return list.length ? list.concat(' · ', f) : [f]; }, []);
  if (c.badge) { art.appendChild(RF.el('span.badge', null, c.badge)); }
  if (c.rating) { art.appendChild(RF.star(c.rating, 'span.score')); }
  return RF.link('a.card' + (rank ? '.rank' : '') + (rank > 9 ? '.two' : ''), RF.watchPath(c.source_id, c.id), { title: c.title }, [
    rank ? RF.el('span.num', { 'aria-hidden': 'true' }, rank) : null, art, RF.el('span.name', null, c.title), RF.el('span.sub', null, facts)
  ]);
};

RF.progressCard = function (p, removed) {
  var card, img, wash = RF.el('i.bg'), bar = RF.el('i'), tile = RF.el('span.art.tile', null, wash);
  var share = p.duration_secs > 0 ? Math.min(100, Math.round(p.position_secs / p.duration_secs * 100)) : 0;
  var left = p.duration_secs > 0 ? Math.max(1, Math.round((p.duration_secs - p.position_secs) / 60)) + ' min left' : 'Up next';
  var remove = RF.el('button.remove', { type: 'button', 'aria-label': 'Remove ' + p.title + ' from Continue Watching' }, RF.el('span', null, '×'));
  if (p.poster_url) {
    img = RF.el('img', { alt: '' });
    img.onload = function () {
      /* An upright cover would lose most of itself in a wide card, so it stands beside the text instead. */
      if (img.naturalWidth < img.naturalHeight * 1.2) {
        wash.style.backgroundImage = 'url("' + RF.sized(p.poster_url, 64) + '")';
        tile.className += ' tall';
      }
      tile.className += ' in';
    };
    img.src = p.poster_url;
    tile.appendChild(img);
  }
  bar.style.width = share + '%';
  tile.appendChild(RF.el('span.cap', null, [
    RF.el('b', null, p.title), p.episode_label ? RF.el('span', null, p.episode_label) : null, left ? RF.el('em', null, left) : null
  ]));
  tile.appendChild(RF.el('span.go', null, RF.icon('play')));
  tile.appendChild(RF.el('span.bar', null, bar));
  remove.onclick = function () {
    RF.request('DELETE', '/api/progress' + RF.query({ source: p.source_id, item: p.item_id }), null, function (error) {
      if (error) { RF.toast(error.message); return; }
      card.parentNode.removeChild(card);
      removed();
    });
  };
  card = RF.el('div.card.wide', null, [
    RF.link('a', RF.watchPath(p.source_id, p.item_id) + RF.query({ ep: p.episode_id, play: 1 }), {}, tile), remove
  ]);
  return card;
};

/* Moves a row smoothly to a place; scrollTo({behavior}) does not exist on iOS 10. */
RF.glide = function (row, to) {
  var from = row.scrollLeft, start = new Date().getTime();
  row.rfGoal = Math.max(0, Math.min(to, row.scrollWidth - row.clientWidth));
  clearInterval(row.rfGlide);
  row.rfGlide = setInterval(function () {
    var t = Math.min(1, (new Date().getTime() - start) / 260);
    row.scrollLeft = from + (row.rfGoal - from) * (1 - (1 - t) * (1 - t));
    if (t === 1) { clearInterval(row.rfGlide); row.rfGlide = 0; }
  }, 16);
};

RF.arrow = function (row, title, direction) {
  return RF.el('button.arrow', {
    type: 'button', 'aria-label': 'Scroll ' + title + (direction < 0 ? ' left' : ' right'),
    onclick: function () { RF.glide(row, row.scrollLeft + direction * Math.max(200, row.clientWidth - 180)); }
  }, RF.icon(direction < 0 ? 'left' : 'right'));
};

/* Lets a mouse pull a row along or roll it with the wheel. Fingers can scroll it without this. */
RF.pull = function (row) {
  var from, start, pulled = false;
  if (!window.matchMedia || !window.matchMedia('(hover: hover)').matches) { return; }
  function move(e) {
    if (Math.abs(e.clientX - from) > 5) { pulled = true; }
    if (pulled) { row.scrollLeft = start - (e.clientX - from); }
  }
  function drop() {
    document.removeEventListener('mousemove', move, false);
    document.removeEventListener('mouseup', drop, false);
    /* The click that follows belongs to the pull, the next one does not. */
    setTimeout(function () { pulled = false; }, 0);
  }
  row.addEventListener('mousedown', function (e) {
    if (e.button !== 0) { return; }
    /* Otherwise the browser would mark the text or carry the picture away. */
    e.preventDefault();
    clearInterval(row.rfGlide);
    row.rfGlide = 0;
    from = e.clientX;
    start = row.scrollLeft;
    document.addEventListener('mousemove', move, false);
    document.addEventListener('mouseup', drop, false);
  }, false);
  row.addEventListener('click', function (e) {
    if (pulled) { e.preventDefault(); e.stopPropagation(); }
  }, true);
  row.addEventListener('wheel', function (e) {
    var by = e.deltaY * (e.deltaMode === 1 ? 34 : e.deltaMode === 2 ? row.clientWidth : 1), at = row.rfGlide ? row.rfGoal : row.scrollLeft;
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY) || e.ctrlKey || e.shiftKey) { return; }
    /* At either end, and while the page itself is on the move, the wheel scrolls the page as usual. */
    if ((by < 0 ? at < 1 : at > row.scrollWidth - row.clientWidth - 1) || new Date().getTime() - RF.pageMoved < 250) { return; }
    e.preventDefault();
    RF.glide(row, at + by * 1.6);
  }, false);
};
RF.pageMoved = 0;
window.addEventListener('scroll', function () {
  var moved = window.pageYOffset > 24;
  RF.pageMoved = new Date().getTime();
  /* On a phone the page then dissolves under the bar on top. */
  if (moved !== document.body.hasAttribute('data-moved')) {
    if (moved) { document.body.setAttribute('data-moved', ''); } else { document.body.removeAttribute('data-moved'); }
  }
}, false);

/* Tells when a finger wipes sideways over `node`: turn(1) for the next, turn(-1) for the one before. Until then the
   node follows the finger a little. */
RF.wipe = function (node, turn) {
  var x, y, by, sideways;
  function rest() {
    node.style.webkitTransition = node.style.transition = '';
    node.style.webkitTransform = node.style.transform = '';
  }
  node.addEventListener('touchstart', function (e) {
    x = e.touches[0].clientX;
    y = e.touches[0].clientY;
    by = 0;
    sideways = e.touches.length > 1 ? false : null;
  }, false);
  node.addEventListener('touchmove', function (e) {
    var down = e.touches[0].clientY - y;
    by = e.touches[0].clientX - x;
    if (sideways === null && Math.abs(by) + Math.abs(down) > 8) { sideways = Math.abs(by) > Math.abs(down); }
    if (!sideways) { return; }
    e.preventDefault();
    node.style.webkitTransition = node.style.transition = 'none';
    node.style.webkitTransform = node.style.transform = 'translateX(' + Math.round(by * 0.45) + 'px)';
  }, false);
  node.addEventListener('touchend', function () {
    if (sideways) {
      rest();
      if (Math.abs(by) > 36) { turn(by < 0 ? 1 : -1); }
    }
    sideways = false;
  }, false);
  node.addEventListener('touchcancel', rest, false);
};

RF.ROW = 20;

/* One horizontal row. At most 20 cards are in the page until "Load more" is tapped: iPad 4 has 1 GB of memory.
   make(item, index) builds a card; `all` is where "View more" leads. */
RF.shelf = function (title, items, make, all) {
  var row = RF.el('div.row'), shown = 0, parts = title.split(' • ');
  var button = RF.el('button', { type: 'button', onclick: function () { fill(); } });
  /* The button lies over an empty cover, so it is exactly as large as its neighbours. */
  var more = RF.el('div.more-card', null, [RF.el('span.art'), button]);
  var head = RF.el('div.shelf-head', null, [
    RF.el('h2', null, [parts[1] || title, parts[1] ? RF.el('small', null, parts[0]) : null]),
    all ? RF.link('a.all', all, { 'aria-label': 'View more: ' + title }, ['View more', RF.icon('right')]) : null,
    RF.arrow(row, title, -1), RF.arrow(row, title, 1)
  ]);
  function fill() {
    var end = Math.min(items.length, shown + RF.ROW);
    var batch = document.createDocumentFragment();
    if (more.parentNode) { row.removeChild(more); }
    for (; shown < end; shown++) { batch.appendChild(make(items[shown], shown)); }
    if (shown < items.length) {
      RF.clear(button).appendChild(RF.icon('plus'));
      button.appendChild(document.createTextNode('Load ' + (items.length - shown) + ' more'));
      batch.appendChild(more);
    }
    row.appendChild(batch);
  }
  fill();
  /* Once it is on the page: arrows are only useful when there is something to scroll to. */
  setTimeout(function () { if (row.scrollWidth <= row.clientWidth + 4) { head.className += ' fits'; } }, 0);
  return RF.el('section.shelf', null, [head, row]);
};

RF.grid = function (root, items, showSource) {
  var grid = RF.el('div.grid');
  var shown = 0;
  var button = RF.el('button.btn', { type: 'button' }, 'Load more');
  function fill() {
    var end = Math.min(items.length, shown + 24);
    for (; shown < end; shown++) { grid.appendChild(RF.card(items[shown], showSource)); }
    if (shown >= items.length && button.parentNode) { button.parentNode.removeChild(button); }
  }
  root.appendChild(grid);
  if (items.length > 24) { root.appendChild(RF.el('div.pager', null, button)); }
  button.onclick = fill;
  fill();
};

RF.toggleList = function (card, listed, done) {
  var body = { source_id: card.source_id, item_id: card.id, title: card.title, poster_url: card.poster, media_type: card.media_type, year: card.year };
  var after = function (error) {
    if (error) { RF.toast(error.message); return; }
    RF.toast(listed ? 'Removed from My List' : 'Added to My List');
    done(!listed);
  };
  if (listed) {
    RF.request('DELETE', '/api/mylist' + RF.query({ source: card.source_id, item: card.id }), null, after);
  } else {
    RF.post('/api/mylist', body, after);
  }
};

RF.listButton = function (card, listed) {
  var button = RF.el('button.btn', { type: 'button' });
  function draw() {
    RF.clear(button);
    button.appendChild(RF.icon(listed ? 'check' : 'plus'));
    button.appendChild(document.createTextNode('My List'));
    button.setAttribute('aria-pressed', listed ? 'true' : 'false');
  }
  button.onclick = function () {
    RF.toggleList(card, listed, function (now) {
      listed = now;
      /* The button is drawn again with every slide and episode. */
      card.in_my_list = now;
      RF.listed[card.source_id + '|' + card.id] = now;
      draw();
    });
  };
  draw();
  return button;
};

RF.select = function (label, options, value, change) {
  var select = RF.el('select.input', { 'aria-label': label });
  var i;
  for (i = 0; i < options.length; i++) { select.appendChild(RF.el('option', { value: options[i][0] }, options[i][1])); }
  select.value = value;
  select.onchange = function () { change(select.value); };
  return select;
};

/* 12-profiles.js */
/* Who is watching: a face for everybody in the house, the page to choose one, and the page to change them. */

/* The faces. Each is a colour and a drawing of 100 by 100 points: circles, ellipses and paths, filled or (with `w`) drawn as
   a line. `K` is the dark of eyes and mouths. */
RF.faces = (function () {
  var K = '#1a1c2e', W = '#ffffff';
  function c(x, y, r, f) { return ['circle', { cx: x, cy: y, r: r, fill: f || W }]; }
  function e(x, y, rx, ry, f) { return ['ellipse', { cx: x, cy: y, rx: rx, ry: ry, fill: f || W }]; }
  function p(d, f) { return ['path', { d: d, fill: f || W }]; }
  function l(d, w, f) { return ['path', { d: d, fill: 'none', stroke: f || K, 'stroke-width': w || 3.4, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }]; }
  function eyes(x1, x2, y, r) { return [c(x1, y, r || 4.2, K), c(x2, y, r || 4.2, K), c(x1 + 1.4, y - 1.5, 1.3), c(x2 + 1.4, y - 1.5, 1.3)]; }
  function cheeks(x1, x2, y, f) { return [e(x1, y, 4.5, 3, f), e(x2, y, 4.5, 3, f)]; }
  function smile(x, y, w) { return l('M' + (x - w) + ' ' + y + 'q' + w + ' ' + w * 1.1 + ' ' + 2 * w + ' 0'); }
  return {
    star: ['#3d6bff', '#16307a', [p('M50 13c3 0 5 2 6.5 5.5l6 13.5c1 2.4 3 3.8 5.6 4.1l14.7 1.8c7 .9 9.2 7.5 4.1 12.2L76.1 60.2c-1.9 1.8-2.6 4-2.1 6.6l3 14.5c1.4 6.9-4.3 10.9-10.3 7.5L54 81.6c-2.6-1.5-5.4-1.5-8 0l-12.7 7.2c-6 3.4-11.7-.6-10.3-7.5l3-14.5c.5-2.6-.2-4.8-2.1-6.6L13.1 50.1C8 45.4 10.2 38.8 17.2 37.9l14.7-1.8c2.6-.3 4.6-1.7 5.6-4.1l6-13.5C45 15 47 13 50 13z')].concat(eyes(41, 59, 52), cheeks(34.5, 65.5, 60, '#ffc9d6'), [smile(50, 59, 5.5)])],
    moon: ['#7a5cff', '#2a1c66', [p('M66 16a38 38 0 1 0 17 53A31 31 0 0 1 66 16z', '#ffe9a8'), l('M36 48q4 3.5 8 0'), l('M53 56q4 3.5 7 1'), l('M40 63q4 4.5 9 3'), c(76, 30, 2.6), c(86, 45, 1.8), c(70, 44, 1.6)]],
    planet: ['#ff6b9a', '#6b1746', [e(50, 53, 43, 11, '#ffd1de'), c(50, 50, 27, '#ff9fbd'), p('M24 43q26 12 52 0a27 27 0 0 0-3.5-7q-22 9-45 0a27 27 0 0 0-3.5 7z', '#ffb9cf'), l('M8.5 56Q22 67.5 50 67.5T91.5 56', 5, '#ffd1de')].concat(eyes(42, 58, 49), [smile(50, 55, 4.5)])],
    sun: ['#ffb53d', '#b14a12', [l('M50 10v9M50 81v9M10 50h9M81 50h9M21.7 21.7l6.4 6.4M71.9 71.9l6.4 6.4M21.7 78.3l6.4-6.4M71.9 28.1l6.4-6.4', 6, '#fff3c4'), c(50, 50, 24, '#fff3c4')].concat(eyes(42, 58, 48), cheeks(36, 64, 55, '#ffc08a'), [smile(50, 54, 5.5)])],
    cloud: ['#4cc3e8', '#125a80', [p('M29 72a17 17 0 0 1-2.5-33.8A24 24 0 0 1 72 35.5 18.5 18.5 0 0 1 72 72z'), p('M36 78l-3 8M50 78l-3 8M64 78l-3 8', 'none'), l('M37 79l-2.5 7M51 79l-2.5 7M65 79l-2.5 7', 4, '#d8f4ff')].concat(eyes(41, 58, 53), cheeks(34, 65, 60, '#ffc9d6'), [smile(49.5, 58, 5)])],
    ghost: ['#5a6bd8', '#1c2360', [p('M50 15c-17 0-28 12-28 29v37c0 5 5 6 8 2.5 3-3.5 7-3.5 10 0s7 3.5 10 0 7-3.5 10 0 7 3.5 10 0c3 3.5 8 2.5 8-2.5V44c0-17-11-29-28-29z'), e(41, 45, 4.6, 6.2, K), e(59, 45, 4.6, 6.2, K), c(42.5, 42.5, 1.6), c(60.5, 42.5, 1.6), e(50, 60, 5, 6.5, K)].concat(cheeks(32.5, 67.5, 55, '#ffc9d6'))],
    robot: ['#35c9a3', '#0d5a52', [l('M50 14v11', 4, W), c(50, 13, 4.5, '#ffe36b'), ['rect', { x: 20, y: 26, width: 60, height: 48, rx: 15, fill: W }], ['rect', { x: 27, y: 35, width: 46, height: 24, rx: 12, fill: K }], c(39, 47, 4.6, '#7df5d2'), c(61, 47, 4.6, '#7df5d2'), l('M42 67h16', 4, '#a9bfc0'), ['rect', { x: 11, y: 41, width: 6, height: 17, rx: 3, fill: '#d9fff4' }], ['rect', { x: 83, y: 41, width: 6, height: 17, rx: 3, fill: '#d9fff4' }], p('M37 78h26l5 9H32z', '#d9fff4')]],
    cat: ['#ff8066', '#7a2030', [p('M22 40l1-21c.2-4 3.5-5 6.5-2.5L43 27.5a40 40 0 0 1 14 0l13.5-11c3-2.5 6.3-1.5 6.5 2.5l1 21c2 4 3 8 3 12.5C81 70 67 82 50 82S19 70 19 52.5c0-4.5 1-8.5 3-12.5z', '#fff1e6'), p('M27.5 32l.6-8.5 7.4 5.5zM72.5 32l-.6-8.5-7.4 5.5z', '#ffb3a3')].concat(eyes(38, 62, 50), [p('M47 58.5h6L50 62z', '#ff7f7f'), l('M50 62q-3.5 5.5-8 2.5M50 62q3.5 5.5 8 2.5', 2.6), l('M25 57l-10-2M25 62.5l-9.5 2M75 57l10-2M75 62.5l9.5 2', 2, '#ffd9cc')])],
    owl: ['#a07cff', '#3d2173', [p('M25 22c6 1.5 11 4 14.5 7h21c3.5-3 8.5-5.5 14.5-7 2.5-.6 4 1.5 3.3 4L76 35c3 5 5 11.5 5 18.5C81 72 67.5 85 50 85S19 72 19 53.5C19 46.5 21 40 24 35l-2.3-9c-.7-2.5.8-4.6 3.3-4z', '#d9c8ff'), c(37.5, 48, 13.5), c(62.5, 48, 13.5), c(38.5, 48, 6.5, K), c(61.5, 48, 6.5, K), c(41, 45.5, 2), c(64, 45.5, 2), p('M45.5 57h9L50 65z', '#ffc46b'), l('M39 73q3.5 3.5 7 0M54 73q3.5 3.5 7 0', 2.8, '#a68ae0')]],
    popcorn: ['#ff5a6e', '#6e1024', [c(36, 32, 9.5, '#fff6d8'), c(50, 25, 11, '#fff6d8'), c(64, 32, 9.5, '#fff6d8'), c(43, 36, 9, '#fffdf2'), c(57, 36, 9, '#fffdf2'), p('M26 40h48l-6.5 42c-.4 2.6-2 4-4.5 4H37c-2.5 0-4.1-1.4-4.5-4z'), p('M34 40h8l2 46h-6.5c-1.5 0-2.7-1-3-2.5zM58 40h8l-.5 43.5c-.3 1.5-1.5 2.5-3 2.5H56z', '#ff8a98')].concat(eyes(43, 57, 58), [smile(50, 64, 5)])],
    alien: ['#7bd651', '#1f5a2c', [p('M50 14c-19 0-31 13-31 29 0 20 17 42 31 42s31-22 31-42c0-16-12-29-31-29z', '#dcffc9'), p('M27 42c7-1 15 4 18 13-9 2-18-3-18-13zM73 42c-7-1-15 4-18 13 9 2 18-3 18-13z', K), c(33, 46, 1.8), c(67, 46, 1.8), smile(50, 69, 4.5)]],
    ninja: ['#5f7088', '#161c2b', [c(50, 50, 33, '#2b3248'), p('M20 41h60a33 33 0 0 1 0 16H20a33 33 0 0 1 0-16z', '#ffe3c9'), p('M79 32l14-7-3 10 6 7-15 1z', '#ff5a6e'), p('M18.5 32.5a36 36 0 0 0-1.8 7.5h66.6a36 36 0 0 0-1.8-7.5z', '#ff5a6e'), l('M35 44.5l8 2M65 44.5l-8 2', 3), c(40, 51, 3.8, K), c(60, 51, 3.8, K)]]
  };
}());

/* The picture of a profile, as large as the box around it. */
RF.face = function (name) {
  var f = RF.faces[name] || RF.faces.star, svg, parts, id;
  RF.faceId = (RF.faceId || 0) + 1;
  id = 'face' + RF.faceId;
  svg = RF.draw('0 0 100 100', 'face', [['linearGradient', { id: id, x1: 0, y1: 0, x2: 1, y2: 1 }], ['rect', { width: 100, height: 100, fill: 'url(#' + id + ')' }]].concat(f[2]));
  parts = [[0, f[0]], [1, f[1]]];
  parts.forEach(function (s) {
    var stop = document.createElementNS('http://www.w3.org/2000/svg', 'stop');
    stop.setAttribute('offset', s[0]);
    stop.setAttribute('stop-color', s[1]);
    svg.firstChild.appendChild(stop);
  });
  return svg;
};

RF.people = [];
RF.me = null;

RF.loadPeople = function (done) {
  RF.get('/api/profiles', null, function (error, data) {
    if (!error) {
      RF.people = data.profiles;
      RF.me = data.profiles.filter(function (p) { return p.id === data.current; })[0] || data.profiles[0] || null;
    }
    done(error);
  });
};

/* The server reads the chosen profile from this cookie. Which one was chosen for this visit is kept apart: like at the
   door of a cinema, everybody is asked once each time. */
RF.enter = function (profile, path) {
  document.cookie = 'rf-profile=' + profile.id + '; path=/; max-age=31536000; SameSite=Lax';
  try { sessionStorage.setItem('rf-entered', '1'); } catch (e) { RF.entered = true; }
  RF.me = profile;
  RF.go(/^\/(?!\/)/.test(path || '') ? path : '/', true);
};

RF.hasEntered = function () {
  try { return RF.entered || sessionStorage.getItem('rf-entered') === '1'; } catch (e) { return !!RF.entered; }
};

/* Before the first page of a visit: is there anyone to choose from? */
RF.askWho = function () { return RF.people.length > 1 && !RF.hasEntered(); };

/* /profiles, /profiles/manage, /profiles/new and /profiles/3 */
RF.pages.profiles = function (root, route) {
  var part = route.parts[1] || '', managing = part === 'manage', stage = RF.el('div.door');
  root.appendChild(stage);

  function choose() {
    var row = RF.el('div.people');
    stage.appendChild(RF.el('i.star'));
    stage.appendChild(RF.el('h1', null, managing ? 'Manage profiles' : 'Who’s watching?'));
    RF.people.forEach(function (p, i) {
      var tile = RF.el('button.person' + (RF.me && p.id === RF.me.id ? '.on' : ''), { type: 'button', style: '-webkit-animation-delay:' + i * 50 + 'ms;animation-delay:' + i * 50 + 'ms' }, [
        RF.el('span.pic', null, [RF.face(p.avatar), managing ? RF.el('i.pen', null, RF.icon('pen')) : null]), RF.el('b', null, p.name)
      ]);
      tile.onclick = function () {
        if (managing) { RF.go('/profiles/' + p.id); return; }
        tile.className += ' chosen';
        setTimeout(function () { RF.enter(p, route.params.to); }, 240);
      };
      row.appendChild(tile);
    });
    if (RF.people.length < 12) {
      row.appendChild(RF.link('a.person.new', '/profiles/new', {}, [RF.el('span.pic', null, RF.icon('plus')), RF.el('b', null, 'Add profile')]));
    }
    stage.appendChild(row);
    stage.appendChild(managing ? RF.el('button.btn.main', { type: 'button', onclick: function () { RF.go('/profiles', true); } }, 'Done') : RF.link('a.btn', '/profiles/manage', {}, [RF.icon('pen'), 'Manage profiles']));
  }

  function edit(old) {
    var name = RF.el('input.input', { type: 'text', maxlength: '24', value: old ? old.name : '', placeholder: 'Name', autocomplete: 'off' });
    var names = Object.keys(RF.faces), used = RF.people.map(function (p) { return p.avatar; }), big = RF.el('span.pic'), row = RF.el('div.faces'), save;
    /* A new profile starts with a face nobody has yet. */
    var avatar = old ? old.avatar : names.filter(function (n) { return used.indexOf(n) < 0; })[0] || names[0];
    function draw() {
      RF.clear(big).appendChild(RF.face(avatar));
      RF.clear(row);
      names.forEach(function (n) {
        row.appendChild(RF.el('button.pic' + (n === avatar ? '.on' : ''), { type: 'button', 'aria-label': n, 'aria-pressed': n === avatar ? 'true' : 'false', onclick: function () { avatar = n; draw(); } }, RF.face(n)));
      });
    }
    function done(error) {
      if (error) { RF.toast(error.message); return; }
      RF.loadPeople(function () { RF.go(RF.people.length > 1 ? '/profiles/manage' : '/', true); });
    }
    save = RF.el('button.btn.main', { type: 'submit' }, 'Save');
    stage.className = 'door edit';
    stage.appendChild(RF.el('h1', null, old ? 'Edit profile' : 'New profile'));
    stage.appendChild(RF.el('form', { onsubmit: function (e) {
      e.preventDefault();
      if (!name.value.replace(/\s/g, '')) { name.focus(); return; }
      RF.request(old ? 'PUT' : 'POST', '/api/profiles' + (old ? '/' + old.id : ''), { name: name.value, avatar: avatar }, done);
    } }, [
      RF.el('div.portrait', null, [big, name]), row,
      RF.el('div.btns', null, [save, RF.el('button.btn', { type: 'button', onclick: RF.back }, 'Cancel'), old && RF.people.length > 1 ? RF.confirmButton('Delete profile', 'Tap again: list and progress go too', function () {
        RF.request('DELETE', '/api/profiles/' + old.id, null, done);
      }) : null])
    ]));
    draw();
    if (!old) { name.focus(); }
  }

  RF.loadPeople(RF.live(function (error) {
    var id = parseInt(part, 10);
    if (error) { stage.appendChild(RF.failure(error, function () { RF.render(); })); return; }
    if (part === 'new') { edit(null); } else if (id) { edit(RF.people.filter(function (p) { return p.id === id; })[0] || RF.people[0]); } else { choose(); }
  }));
};

/* 15-menu.js */
/* The filters: a row of pills, each of which opens a list of choices. */

/* Opens `content` below `anchor`, or on a phone as a sheet that comes up from the bottom edge. One menu at a time. */
RF.openMenu = function (anchor, name, content, closed) {
  var sheet = window.innerWidth <= 600, place = anchor.getBoundingClientRect();
  var box = RF.el('div.menu' + (sheet ? '.sheet' : ''), { role: 'dialog', 'aria-label': name }, content);
  var shade = sheet ? RF.el('div.shade') : null;
  /* A tap beside the menu only closes it. Whatever lies there must not open with the same tap, except another filter. */
  function outside(e) {
    if (box.contains(e.target) || anchor.contains(e.target)) { return; }
    close();
    if (!anchor.parentNode || !anchor.parentNode.contains(e.target)) {
      document.addEventListener('click', swallow, true);
      setTimeout(function () { document.removeEventListener('click', swallow, true); }, 500);
    }
  }
  function swallow(e) {
    document.removeEventListener('click', swallow, true);
    e.preventDefault();
    e.stopPropagation();
  }
  function key(e) {
    if (e.keyCode === 27) { close(); anchor.focus(); }
  }
  function close() {
    if (RF.closeMenu !== close) { return; }
    RF.closeMenu = null;
    document.removeEventListener('mousedown', outside, true);
    document.removeEventListener('touchstart', outside, true);
    document.removeEventListener('keydown', key, false);
    anchor.setAttribute('aria-expanded', 'false');
    document.body.removeChild(box);
    if (shade) { document.body.removeChild(shade); }
    if (closed) { closed(); }
  }
  if (RF.closeMenu) { RF.closeMenu(); }
  if (shade) {
    /* The page behind must stay where it is while a finger is on the shade. */
    shade.addEventListener('touchmove', function (e) { e.preventDefault(); }, false);
    shade.onclick = close;
    document.body.appendChild(shade);
  }
  document.body.appendChild(box);
  if (!sheet) {
    box.style.top = Math.round(place.bottom + window.pageYOffset + 8) + 'px';
    box.style.left = Math.round(Math.max(16, Math.min(place.left, document.documentElement.clientWidth - box.offsetWidth - 16))) + 'px';
  }
  RF.closeMenu = close;
  if (!sheet) {
    document.addEventListener('mousedown', outside, true);
    document.addEventListener('touchstart', outside, true);
  }
  document.addEventListener('keydown', key, false);
  anchor.setAttribute('aria-expanded', 'true');
  return box;
};

/* One filter.
   o.name      what is chosen here, for example "Genre"
   o.value     the choice, or several separated by commas
   o.many      several may be chosen, and all of them have to fit
   o.cloud     short choices side by side instead of one below the other
   o.icon      a small picture in front of the name
   o.plain     never looks switched on (the order of a list is no filter)
   o.choices() [[value, label, count], ...]; a count of 0 is not shown
   o.found()   what the button of a sheet says
   o.change(value) */
RF.drop = function (o) {
  var pill = RF.el('button.pill.drop', { type: 'button', 'aria-haspopup': 'dialog', 'aria-expanded': 'false' }), list = null, done = null;
  function chosen() { return o.value ? String(o.value).split(',') : []; }
  function name(value) {
    var all = o.choices(), i;
    for (i = 0; i < all.length; i++) { if (all[i][0] === value) { return all[i][1]; } }
    return value;
  }
  function draw() {
    var on = chosen();
    pill.className = 'pill drop' + (on.length && !o.plain ? ' on' : '');
    RF.clear(pill);
    if (o.icon) { pill.appendChild(RF.icon(o.icon)); }
    pill.appendChild(RF.el('span', null, on.length ? name(on[0]) + (on.length > 1 ? ' +' + (on.length - 1) : '') : o.name));
    pill.appendChild(RF.icon('down'));
  }
  function set(value) {
    o.value = value;
    draw();
    o.change(value);
  }
  function pick(value) {
    var on = chosen(), at = on.indexOf(value);
    if (!o.many) {
      RF.closeMenu();
      set(at < 0 || o.plain ? value : '');
      return;
    }
    if (at < 0) { on.push(value); } else { on.splice(at, 1); }
    set(on.join(','));
    fill();
  }
  function fill() {
    var on = chosen();
    RF.clear(list);
    o.choices().forEach(function (c) {
      var is = on.indexOf(c[0]) >= 0;
      list.appendChild(RF.el('button' + (o.cloud ? '.pill' : '.choice') + (is ? '.on' : ''), { type: 'button', 'aria-pressed': is ? 'true' : 'false', onclick: function () { pick(c[0]); } }, [
        c[1], c[2] ? RF.el('small', null, c[2]) : null, is && !o.cloud ? RF.icon('check') : null
      ]));
    });
  }
  function open() {
    var first;
    if (pill.getAttribute('aria-expanded') === 'true') { RF.closeMenu(); return; }
    list = RF.el('div' + (o.cloud ? '.cloud' : '.choices'));
    done = RF.el('button.btn.main', { type: 'button', onclick: function () { RF.closeMenu(); } }, o.found ? o.found() : 'Done');
    RF.openMenu(pill, o.name, [
      RF.el('div.menu-head', null, [RF.el('b', null, o.name), chosen().length && !o.plain ? RF.el('button', { type: 'button', onclick: function () { RF.closeMenu(); set(''); } }, 'Clear') : null]),
      list, o.many ? RF.el('div.menu-foot', null, done) : null
    ], function () { list = done = null; });
    fill();
    first = list.querySelector('.on') || list.firstChild;
    if (first && document.documentElement.className === 'keys') { first.focus(); }
  }
  pill.onclick = open;
  draw();
  return {
    node: pill,
    /* The choices or the number of titles have changed. */
    refresh: function () {
      draw();
      if (list) { fill(); }
      if (done && o.found) { RF.clear(done).appendChild(document.createTextNode(o.found())); }
    },
    set: function (value) { o.value = value; draw(); }
  };
};

/* 20-browse.js */
/* Home, catalog grids, search and My List. */

/* The featured titles as a deck of covers. The one in front lights the page, and the others are one tap away. */
RF.hero = function (cards) {
  var at = 0, timer = null, i;
  var text = RF.el('div.hero-text'), deck = RF.el('div.deck'), marks = RF.el('div.marks');
  var box = RF.el('section.hero', { 'aria-label': 'Featured' }, [text, deck, marks]);
  var still = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  function show(next) {
    var c = cards[next], words = RF.el('div.rise'), k, place;
    at = next;
    RF.light(c.poster || c.backdrop, c.backdrop);
    words.appendChild(RF.el(c.title.length > 24 ? 'h1.long' : 'h1', null, c.title));
    words.appendChild(RF.facts(c));
    if (c.synopsis) { words.appendChild(RF.el('p', null, c.synopsis)); }
    words.appendChild(RF.el('div.btns', null, [
      RF.link('a.btn.main', RF.watchPath(c.source_id, c.id) + '?play=1', {}, [RF.icon('play'), 'Play Now']),
      RF.listButton(c, !!RF.listed[c.source_id + '|' + c.id])
    ]));
    RF.clear(text).appendChild(words);
    for (k = 0; k < cards.length; k++) {
      place = (k - at + cards.length) % cards.length;
      /* On a phone the previous title looks in from the left, on larger screens it is out of sight. */
      deck.childNodes[k].className = 'cover ' + (place < 3 ? 'c' + place : place === cards.length - 1 ? 'gone' : 'away') + (place > 1 && place === cards.length - 1 ? ' prev' : '');
      if (marks.childNodes[k]) { marks.childNodes[k].className = k === at ? 'mark on' : 'mark'; }
    }
  }
  function auto() {
    clearInterval(timer);
    if (cards.length < 2 || still) { return; }
    timer = setInterval(function () {
      /* Out of sight it would only cost the iPad work while you scroll. */
      if (!document.hidden && window.pageYOffset < box.offsetHeight / 2) { show((at + 1) % cards.length); }
    }, 9000);
  }
  function cover(c, k) {
    var a = RF.link('a', RF.watchPath(c.source_id, c.id), { 'aria-label': c.title }, RF.picture(RF.sized(c.poster || c.backdrop, 480), c.title));
    var open = a.onclick;
    a.onclick = function (e) {
      if (k === at) { return open.call(a, e); }
      e.preventDefault();
      show(k);
      auto();
      return false;
    };
    return a;
  }
  function mark(k) {
    return RF.el('button.mark', { type: 'button', 'aria-label': 'Featured title ' + (k + 1), onclick: function () { show(k); auto(); } }, RF.el('i'));
  }
  for (i = 0; i < cards.length; i++) {
    deck.appendChild(cover(cards[i], i));
    if (cards.length > 1) { marks.appendChild(mark(i)); }
  }
  if (cards.length > 1) { RF.wipe(deck, function (way) { show((at + way + cards.length) % cards.length); auto(); }); }
  show(0);
  auto();
  box.stop = function () { clearInterval(timer); };
  return box;
};

/* Where "View more" leads: the list of this type, narrowed to one source when the shelf has only one. */
RF.shelfPath = function (items) {
  var paths = { movie: '/movies', tv: '/tv', anime: '/anime' }, i;
  for (i = 1; i < items.length; i++) {
    if (items[i].media_type !== items[0].media_type) { return ''; }
  }
  return paths[items[0].media_type] + RF.query({ source: RF.shelfSource(items) });
};

/* The one source all items come from, or '' when there are several. */
RF.shelfSource = function (items) {
  var i;
  for (i = 1; i < items.length; i++) { if (items[i].source_id !== items[0].source_id) { return ''; } }
  return items.length ? items[0].source_id : '';
};

/* Shown while there is nothing to watch yet: the ways to go on. */
RF.welcome = function () {
  var here = RF.machine() === 'phone' ? 'this phone' : 'this PC', url = RF.settings && RF.settings.lan_url;
  function way(path, icon, title, text) {
    return RF.link('a.way', path, {}, [RF.el('i', null, RF.icon(icon)), RF.el('b', null, title), RF.el('span', null, text), RF.icon('right')]);
  }
  return RF.el('div.welcome', null, [
    RF.el('i.star'),
    RF.el('h1', null, 'Welcome to Rustflix'),
    RF.el('p', null, 'Your own streaming home. Add something to watch, then open it on any screen in the house.'),
    way('/start', 'spark', 'Getting started', 'Say what you are into and get sources that fit.'),
    way('/settings/folders', 'folder', 'Add your videos', 'Choose a folder on ' + here + '.'),
    way('/settings/connections', 'globe', 'Connect a source', 'A website, an add-on, a playlist or an API you may use.'),
    way('/settings/devices', 'screens', 'Watch on another screen', url ? 'Open ' + url.replace('http://', '') + ' there, or scan a code.' : 'Get the address for your other devices.')
  ]);
};

RF.listed = {};

RF.loadListed = function (done) {
  RF.get('/api/mylist', null, function (error, list) {
    var i;
    RF.listed = {};
    for (i = 0; !error && i < list.length; i++) { RF.listed[list[i].source_id + '|' + list[i].item_id] = true; }
    done();
  });
};

RF.pages.home = function (root) {
  var hero = null, tries = 0, timer = null, last = '';
  /* The source is only worth naming where a row mixes several. */
  function maker(mixed, ranked) {
    return function (c, i) { return RF.card(c, mixed, ranked && i < 10 ? i + 1 : 0); };
  }
  function draw(home) {
    var i, shelf, items, mixed, ranked, similar = null, counted = false, note = [];
    if (hero) { hero.stop(); hero = null; }
    RF.clear(root);
    root.className = home.hero.length ? 'page full' : 'page';
    if (home.empty) {
      if (RF.isNew()) { RF.go('/start', true); return; }
      root.appendChild(RF.welcome());
      return;
    }
    if (home.hero.length) {
      hero = RF.hero(home.hero);
      root.appendChild(hero);
    }
    if (home.continue_watching.length) {
      shelf = RF.shelf('Continue Watching', home.continue_watching, function (p) {
        return RF.progressCard(p, function () {
          if (!shelf.querySelector('.wide')) { root.removeChild(shelf); }
        });
      });
      root.appendChild(shelf);
    }
    if (home.suggestions && home.suggestions.items.length > 3) {
      root.appendChild(RF.shelf('Suggested for you', home.suggestions.items, maker(false, false)));
    }
    if (home.suggestions && home.suggestions.similar.length) {
      /* Further down, so that it does not look like the same row twice. */
      similar = RF.shelf('Because you watched ' + home.suggestions.because, home.suggestions.similar, maker(false, false));
    }
    for (i = 0; i < home.shelves.length; i++) {
      if (i === 2 && similar) { root.appendChild(similar); similar = null; }
      items = home.shelves[i].items;
      mixed = RF.shelfSource(items) === '';
      /* Numbers only where the site itself lists by popularity, and only once per page. */
      ranked = !counted && !mixed && items.length > 9 && /trend|popular|top/i.test(home.shelves[i].title);
      counted = counted || ranked;
      root.appendChild(RF.shelf(home.shelves[i].title, items, maker(mixed, ranked), RF.shelfPath(items)));
    }
    if (similar) { root.appendChild(similar); }
    for (i = 0; i < home.errors.length; i++) { note.push(home.errors[i].source + ': ' + home.errors[i].message); }
    if (home.pending.length) { root.appendChild(RF.loading('Waiting for ' + home.pending.join(', '))); }
    if (note.length) { root.appendChild(RF.el('div.wrap', null, RF.el('div.note', null, note.join('  '))));}
    if (!home.shelves.length && !home.pending.length && !note.length) {
      root.appendChild(RF.el('div.empty', null, 'Your sources are connected but have nothing to show yet.'));
    }
  }
  var load = RF.live(function () {
    RF.get('/api/home', null, RF.live(function (error, home) {
      if (error) {
        root.className = 'page';
        RF.clear(root).appendChild(RF.failure(error, load));
        return;
      }
      /* Asking again while slow sources load must not restart the page when nothing is new. */
      if (JSON.stringify(home) !== last) {
        last = JSON.stringify(home);
        draw(home);
      }
      tries++;
      if (home.pending.length && tries < 8) { timer = setTimeout(load, 3000); }
    }));
  });
  RF.leave = function () {
    clearTimeout(timer);
    if (hero) { hero.stop(); }
  };
  root.className = 'page full';
  root.appendChild(RF.ghost('home'));
  RF.loadListed(load);
};

/* What can be chosen that is the same for every kind of title. The server adds what it has found: [value, label, count]. */
RF.ranges = [['1-12', '1 to 12 episodes'], ['13-26', '13 to 26 episodes'], ['27-52', '27 to 52 episodes'], ['53-100', '53 to 100 episodes'], ['101-', 'More than 100 episodes']];
RF.points = [['9', '9 and up'], ['8', '8 and up'], ['7', '7 and up'], ['6', '6 and up'], ['5', '5 and up']];
RF.orders = [['', 'Default order'], ['rating', 'Best rated'], ['year', 'Newest first'], ['title', 'Title A to Z'], ['new', 'Just added']];

/* Keeps the cards that stay, so nothing flickers while more are being found. */
RF.arrange = function (grid, items, showSource) {
  var have = {}, node, i, key, card;
  for (node = grid.firstChild; node; node = node.nextSibling) { have[node.rfKey] = node; }
  for (i = 0; i < items.length; i++) {
    key = items[i].source_id + '|' + items[i].id;
    card = have[key] || RF.card(items[i], showSource);
    card.rfKey = key;
    if (grid.childNodes[i] !== card) { grid.insertBefore(card, grid.childNodes[i] || null); }
  }
  while (grid.childNodes.length > items.length) { grid.removeChild(grid.lastChild); }
};

/* Movies, TV Shows and Anime. Without a wish this is the list of the sources themselves, page by page. With one it is
   what Rustflix knows about their titles, and that keeps growing while the page is open. */
RF.catalogPage = function (type, title) {
  return function (root, route) {
    var wish = {}, drops = [], choices = null, sources = [], siteGenres = [], found = null, timer = null, tries = 0, turn = 0;
    var keys = ['q', 'genre', 'season', 'year', 'format', 'status', 'language', 'rating', 'episodes', 'source', 'hide', 'sort'];
    var head = RF.el('div.head', null, RF.el('h1.title', null, title));
    var bar = RF.el('div.filters', { role: 'group', 'aria-label': 'Filters' }), line = RF.el('div.found', { role: 'status' }), body = RF.el('div');
    var word = RF.el('input.input', { type: 'search', placeholder: 'Find in ' + title, 'aria-label': 'Find in ' + title, autocorrect: 'off', autocapitalize: 'off', autocomplete: 'off', spellcheck: 'false' });
    var many = { movie: ['movie', 'movies'], tv: ['series', 'series'], anime: ['anime', 'anime'] }[type];
    keys.forEach(function (k) { wish[k] = route.params[k] || ''; });
    wish.page = parseInt(route.params.page, 10) || 1;

    /* The source alone is no wish: its own list shows everything it has. */
    function wished() { return keys.some(function (k) { return k !== 'source' && wish[k]; }); }
    function filtered() { return keys.some(function (k) { return k !== 'sort' && wish[k]; }); }
    function count() { return found ? found.total + ' ' + many[found.total === 1 ? 0 : 1] : ''; }

    function clear() {
      keys.forEach(function (k) { wish[k] = ''; });
      word.value = '';
      drops.forEach(function (d) { d.set(''); });
      apply();
    }
    function apply() {
      wish.page = 1;
      remember();
      load();
    }
    /* The address keeps the wishes for Back and for bookmarks, but one step back leaves the page. */
    function remember() {
      var all = {};
      keys.forEach(function (k) { all[k] = wish[k]; });
      all.page = wish.page > 1 ? wish.page : '';
      history.replaceState(history.state, '', '/' + route.name + RF.query(all));
    }
    function add(key, name, list, extra, place) {
      var o = extra || {}, d;
      o.name = name;
      o.value = wish[key];
      o.choices = list;
      o.change = function (value) { wish[key] = value; apply(); };
      if (o.many) { o.found = function () { return found && wished() ? 'Show ' + count() : 'Done'; }; }
      d = RF.drop(o);
      drops.push(d);
      (place || bar).appendChild(d.node);
    }
    /* Always the same choices, with the number of titles where the server knows it. */
    function counted(fixed, key) {
      return function () {
        var numbers = {};
        if (choices) { choices[key].forEach(function (c) { numbers[c[0]] = c[2]; }); }
        return fixed.map(function (f) { return [f[0], f[1], numbers[f[0]] || 0]; });
      };
    }
    function genres() {
      var list = choices ? choices.genres.slice() : [], have = {};
      list.forEach(function (g) { have[g[0]] = true; });
      siteGenres.forEach(function (g) { if (!have[g.toLowerCase()]) { have[g.toLowerCase()] = true; list.push([g.toLowerCase(), g, 0]); } });
      return list;
    }
    function refresh() { drops.forEach(function (d) { d.refresh(); }); }

    function build() {
      word.value = wish.q;
      word.oninput = function () {
        clearTimeout(RF.wordTimer);
        RF.wordTimer = setTimeout(RF.live(function () { wish.q = word.value.replace(/^\s+|\s+$/g, ''); apply(); }), 350);
      };
      bar.appendChild(RF.el('span.find', null, [RF.icon('search'), word]));
      add('genre', 'Genre', genres, { many: true, cloud: true });
      if (type === 'anime') { add('season', 'Season', counted([['winter', 'Winter'], ['spring', 'Spring'], ['summer', 'Summer'], ['fall', 'Fall']], 'seasons')); }
      add('year', 'Year', function () { return choices ? choices.years : []; }, { cloud: true });
      if (type === 'anime') { add('format', 'Type', counted([['series', 'Series'], ['film', 'Film'], ['ova', 'OVA'], ['ona', 'ONA'], ['special', 'Special']], 'formats')); }
      if (type !== 'movie') { add('status', 'Status', counted([['airing', 'Airing'], ['finished', 'Finished'], ['upcoming', 'Upcoming']], 'statuses')); }
      add('language', 'Language', counted([['dub', 'Dub'], ['sub', 'Sub']], 'languages'));
      add('rating', 'Rating', function () { return RF.points; });
      if (type !== 'movie') { add('episodes', 'Episodes', function () { return RF.ranges; }); }
      if (sources.length > 1) { add('source', 'Source', function () { return sources.map(function (s) { return [s.id, s.name]; }); }); }
      add('hide', 'Hide', function () { return [['watched', 'What I have watched'], ['list', 'What is in My List']]; }, { many: true });
      add('sort', 'Default order', function () { return RF.orders; }, { plain: true, icon: 'sort' }, head);
    }

    function say() {
      RF.clear(line);
      if (found && wished()) {
        line.appendChild(RF.el('b', null, count()));
        if (found.learning && tries < 60) {
          line.appendChild(RF.el('i.spin.tiny'));
          line.appendChild(RF.el('span', null, found.unread ? 'Checking ' + found.unread + ' more' : 'Looking for more'));
        } else if (found.learning) {
          line.appendChild(RF.el('button', { type: 'button', onclick: function () { tries = 0; ask(turn, false); } }, 'Look for more'));
        }
      }
      if (filtered()) { line.appendChild(RF.el('button.reset', { type: 'button', onclick: clear }, 'Clear all')); }
    }

    /* What Rustflix knows. Asked again every few seconds while it is still reading. */
    function ask(mine, first) {
      var q = { type: type, pages: wish.page };
      keys.forEach(function (k) { q[k] = wish[k]; });
      RF.get('/api/titles', q, RF.live(function (error, data) {
        var grid;
        if (mine !== turn) { return; }
        if (error) { if (first) { RF.clear(body).appendChild(RF.failure(error, load)); } return; }
        found = data;
        tries++;
        grid = body.querySelector('.grid.live');
        if (!data.items.length) {
          RF.clear(body).appendChild(data.learning && tries < 60 ? RF.loading('Looking through your sources') : RF.el('div.empty', null, [
            RF.el('p', { style: 'margin-bottom:16px' }, 'Nothing fits all of these wishes.'), RF.el('button.btn', { type: 'button', onclick: clear }, 'Clear all')
          ]));
        } else {
          if (!grid) {
            RF.clear(body);
            grid = body.appendChild(RF.el('div.grid.live'));
            body.appendChild(RF.el('div.pager', null, RF.el('button.btn', { type: 'button', onclick: function () { wish.page++; remember(); ask(turn, false); } }, 'Load more')));
          }
          RF.arrange(grid, data.items, !wish.source && sources.length > 1);
          body.lastChild.style.display = data.has_more ? '' : 'none';
        }
        say();
        clearTimeout(timer);
        if (data.learning && tries < 60) {
          timer = setTimeout(RF.live(function () { if (!document.hidden) { ask(turn, false); } else { again(); } }), 2500);
          if (tries % 4 === 0) { learn(); }
        } else { learn(); }
      }));
    }
    /* Nobody looks at the page right now. */
    function again() { timer = setTimeout(RF.live(function () { if (document.hidden) { again(); } else { ask(turn, false); } }), 2500); }

    function learn() {
      RF.get('/api/titles/choices', { type: type }, RF.live(function (error, data) {
        if (!error) { choices = data; refresh(); }
      }));
    }

    /* The list of the sources, in their own order. */
    function list(mine) {
      RF.get('/api/catalog', { type: type, source: wish.source, page: wish.page }, RF.live(function (error, data) {
        if (mine !== turn) { return; }
        RF.clear(body);
        if (error) { body.appendChild(RF.failure(error, load)); return; }
        siteGenres = data.genres;
        data.errors.forEach(function (e) { body.appendChild(RF.el('div.note', null, e.source + ': ' + e.message)); });
        if (data.items.length) {
          RF.grid(body, data.items, !wish.source);
        } else {
          body.appendChild(RF.el('div.empty', null, wish.page > 1 ? 'Nothing on this page.' : 'Nothing here yet. Your sources list no ' + title.toLowerCase() + '.'));
        }
        if (wish.page > 1 || data.has_more) {
          body.appendChild(RF.el('div.pager', null, [
            RF.el('button.btn', { type: 'button', disabled: wish.page <= 1, onclick: function () { turnPage(-1); } }, 'Prev'),
            RF.el('span', null, 'Page ' + wish.page),
            RF.el('button.btn', { type: 'button', disabled: !data.has_more, onclick: function () { turnPage(1); } }, 'Next')
          ]));
        }
        learn();
      }));
    }
    function turnPage(by) {
      RF.go('/' + route.name + RF.query({ source: wish.source, page: wish.page + by > 1 ? wish.page + by : '' }));
    }

    function load() {
      turn++;
      tries = 0;
      clearTimeout(timer);
      if (wished()) {
        if (!body.querySelector('.grid.live')) { RF.clear(body).appendChild(RF.ghost('grid')); }
        ask(turn, true);
      } else {
        found = null;
        say();
        RF.clear(body).appendChild(RF.ghost('grid'));
        list(turn);
      }
    }

    root.appendChild(RF.el('div.wrap', null, [head, bar, line, body]));
    RF.leave = function () {
      clearTimeout(timer);
      clearTimeout(RF.wordTimer);
      if (RF.closeMenu) { RF.closeMenu(); }
    };
    RF.get('/api/sources', null, RF.live(function (error, all) {
      sources = error ? [] : all.filter(function (s) { return s.media_types.indexOf(type) >= 0; });
      build();
      remember();
      load();
    }));
  };
};

RF.pages.movies = RF.catalogPage('movie', 'Movies');
RF.pages.tv = RF.catalogPage('tv', 'TV Shows');
RF.pages.anime = RF.catalogPage('anime', 'Anime');

RF.pages['my-list'] = function (root) {
  var wrap = RF.el('div.wrap', null, RF.el('h1.title', { style: 'margin-bottom:16px' }, 'My List'));
  root.appendChild(wrap);
  RF.get('/api/mylist', null, RF.live(function (error, list) {
    var cards = [], i;
    if (error) { wrap.appendChild(RF.failure(error)); return; }
    for (i = 0; i < list.length; i++) {
      cards.push({ source_id: list[i].source_id, id: list[i].item_id, title: list[i].title, poster: list[i].poster_url, year: list[i].year, media_type: list[i].media_type });
    }
    if (cards.length) { RF.grid(wrap, cards, false); } else { wrap.appendChild(RF.el('div.empty', null, 'Tap "+ My List" on any title to keep it here.')); }
  }));
};

/* Every source is asked separately, so fast ones show up without waiting for slow ones. */
RF.pages.search = function (root, route) {
  var query = route.params.q || '';
  var chips = RF.el('div.chips'), status = RF.el('div.muted', { role: 'status' }), body = RF.el('div', { style: 'margin-top:12px' });
  var results = {}, names = {}, problems = [], waiting = 0, chosen = '', running = [];
  if (document.activeElement !== RF.searchBox) { RF.searchBox.value = query; }
  root.appendChild(RF.el('div.wrap', null, [RF.el('h1.title.quote', null, 'Results for “' + query + '”'), chips, status, body]));
  function chip(id, label) {
    return RF.el('button.pill' + (chosen === id ? '.on' : ''), { type: 'button', 'aria-pressed': chosen === id ? 'true' : 'false', onclick: function () { chosen = id; draw(); } }, label);
  }
  function draw() {
    var id, all = [], more = true, i, total = 0;
    for (id in results) { if (Object.prototype.hasOwnProperty.call(results, id)) { total += results[id].length; } }
    RF.clear(chips).appendChild(chip('', 'All (' + total + ')'));
    for (id in results) {
      if (Object.prototype.hasOwnProperty.call(results, id) && results[id].length) { chips.appendChild(chip(id, names[id] + ' (' + results[id].length + ')')); }
    }
    if (chosen) {
      all = results[chosen] || [];
    } else {
      for (i = 0; more; i++) {
        more = false;
        for (id in results) {
          if (Object.prototype.hasOwnProperty.call(results, id) && results[id][i]) { all.push(results[id][i]); more = true; }
        }
      }
    }
    RF.clear(status).appendChild(document.createTextNode(waiting ? 'Searching ' + waiting + (waiting === 1 ? ' more source' : ' more sources') : problems.join('  ')));
    RF.clear(body);
    if (all.length) { RF.grid(body, all, !chosen); } else if (!waiting) { body.appendChild(RF.el('div.empty', null, 'Nothing found. Check the spelling or try fewer words.')); }
  }
  RF.leave = function () {
    var i;
    for (i = 0; i < running.length; i++) { running[i].abort(); }
  };
  RF.get('/api/sources', null, RF.live(function (error, sources) {
    if (error) { body.appendChild(RF.failure(error)); return; }
    waiting = sources.length;
    sources.forEach(function (s) {
      names[s.id] = s.name;
      results[s.id] = [];
      running.push(RF.get('/api/search', { q: query, source: s.id }, RF.live(function (problem, data) {
        waiting--;
        if (problem) {
          if (problem.code !== 'unsupported') { problems.push(s.name + ': ' + problem.message); }
        } else {
          results[s.id] = data.items;
        }
        draw();
      })));
    });
    draw();
  }));
};

/* 25-hls.js */
/* HLS where the browser cannot play it by itself, as in Firefox and Zen. There hls.js (hls.min.js, Apache-2.0) feeds the
   <video> element. The iPad, Safari, and current Chrome and Edge have a player of their own and never load it. */

RF.hls = (function () {
  var own = !!document.createElement('video').canPlayType('application/vnd.apple.mpegurl');
  /* Asked for by name, because iOS 10 does not have it. */
  var helped = !own && 'MediaSource' in window;
  var waiting = null;

  /* Calls `done` once the library has arrived, or could not be loaded. */
  function load(done) {
    var script;
    function finish() {
      var list = waiting, i;
      waiting = null;
      for (i = 0; i < list.length; i++) { list[i](); }
    }
    if (window.Hls) { done(); return; }
    if (waiting) { waiting.push(done); return; }
    waiting = [done];
    script = document.createElement('script');
    script.src = '/hls.min.js';
    script.onload = script.onerror = finish;
    document.body.appendChild(script);
  }

  /* The PC may still be converting the wanted piece, and by itself gives up after 40 seconds. */
  function patience(first, retries) {
    var pause = { maxNumRetry: retries, retryDelayMs: 1000, maxRetryDelayMs: 8000 };
    return { 'default': { maxTimeToFirstByteMs: first, maxLoadTimeMs: 120000, timeoutRetry: { maxNumRetry: 1, retryDelayMs: 0, maxRetryDelayMs: 0 }, errorRetry: pause } };
  }

  /* How far the video is loaded, from where it stands. */
  function loadedTo(video) {
    var b = video.buffered, to = 0, i;
    for (i = 0; i < b.length; i++) { if (b.start(i) <= video.currentTime + 0.5) { to = b.end(i); } }
    return to;
  }

  /* A video may end a little before the length its playlist promises, for example when its subtitles are longer. The last
     pieces are then empty or missing. Marks them as gaps; false means this error is something else. */
  function skipRest(player, video, data) {
    var list = player.latestLevelDetails, piece = data.frag, i;
    if (!piece || !list || list.live || list.edge - piece.start > 30 || loadedTo(video) < piece.start - 1) { return false; }
    if (data.details !== 'fragLoadError' && !/no media/.test(data.reason)) { return false; }
    for (i = 0; i < list.fragments.length; i++) {
      /* The tag is what an #EXT-X-GAP in the playlist leaves here; without it hls.js would try again. */
      if (list.fragments[i].sn >= piece.sn) { list.fragments[i].gap = true; list.fragments[i].tagList.push(['GAP']); }
    }
    return true;
  }

  /* Whether only gaps follow what is loaded. hls.js would wait there forever, and the next episode would never start. */
  function complete(player, video) {
    var list = player.latestLevelDetails, last;
    if (!list || list.live) { return false; }
    last = list.fragments.length - 1;
    while (last >= 0 && list.fragments[last].gap) { last--; }
    return last >= 0 && last < list.fragments.length - 1 && loadedTo(video) > list.fragments[last].end - 1;
  }

  /* Plays `url` from `at` seconds. `begin` starts the video once it has a source; `failed` is called when it cannot go on. */
  function play(video, url, at, begin, failed) {
    var player = null, over = false, stopped = false, watch = null, known = false, sound = false;

    /* `silent`: the server sent nothing usable, so there is nothing to convert either. */
    function giveUp(silent) {
      if (over) { return; }
      over = true;
      setTimeout(function () { if (!stopped) { failed(silent === true); } }, 0);
    }

    load(function () {
      var Hls = window.Hls, resume = false, coming = {}, still = 0, last = -1;
      if (over) { return; }
      if (!Hls || !Hls.isSupported()) { giveUp(); return; }
      player = new Hls({
        startPosition: at > 0 ? at : -1,
        /* Live channels have no end. The page relies on that and remembers no position for them. */
        liveDurationInfinity: true,
        maxBufferLength: 60, maxMaxBufferLength: 120, backBufferLength: 60,
        /* Start sharp instead of with the smallest picture. */
        abrEwmaDefaultEstimate: 5000000,
        manifestLoadPolicy: patience(60000, 1), playlistLoadPolicy: patience(60000, 2), fragLoadPolicy: patience(50000, 4), keyLoadPolicy: patience(20000, 3)
      });

      function on(name, what) { player.on(Hls.Events[name], what); }

      /* After damaged data hls.js puts the video together again, and browsers pause it for that. */
      on('MEDIA_DETACHING', function () { resume = !video.paused; });
      on('MEDIA_ATTACHED', function () { if (resume) { resume = false; begin(); } });
      on('BUFFER_CODECS', function (name, tracks) { known = true; sound = sound || !!(tracks.audio || tracks.audiovideo); });

      /* What has been asked for and is not here yet: the playlist, the list of a quality, pieces of picture or sound. */
      function expect(kind, value) {
        return function (name, data) { coming[data.frag ? data.frag.type : kind] = value; };
      }
      on('MANIFEST_LOADING', expect('playlist', true));
      on('MANIFEST_LOADED', expect('playlist', false));
      on('LEVEL_LOADING', expect('level', true));
      on('LEVEL_LOADED', expect('level', false));
      on('FRAG_LOADING', expect('main', true));
      on('FRAG_LOADED', expect('main', false));

      function finish() {
        if (complete(player, video)) { player.trigger(Hls.Events.BUFFER_EOS, {}); }
      }
      on('FRAG_BUFFERED', finish);
      on('ERROR', function (name, data) {
        if (over) { return; }
        if (data.frag) { coming[data.frag.type] = false; }
        if (data.fatal) {
          if (!skipRest(player, video, data)) { giveUp(data.type === Hls.ErrorTypes.NETWORK_ERROR); return; }
          player.startLoad(video.currentTime);
        }
        finish();
      });

      /* The picture stands still and nothing is on its way: too damaged to go on like this. */
      watch = setInterval(function () {
        var idle = !coming.playlist && !coming.level && !coming.main && !coming.audio;
        still = idle && !video.paused && !video.ended && video.readyState < 3 && video.currentTime === last ? still + 1 : 0;
        last = video.currentTime;
        if (still === 3) { giveUp(); }
      }, 5000);

      player.loadSource(url);
      player.attachMedia(video);
      begin();
    });
    return {
      /* The browser found no sound it can play. There may be some, in a format it does not know. */
      silent: function () { return known && !sound; },
      stop: function () {
        over = stopped = true;
        clearInterval(watch);
        if (player) { player.destroy(); player = null; }
      }
    };
  }

  return { own: own, helped: helped, load: load, play: play };
}());

/* WebM as most free films have it. A device that knows it needs no conversion; Safari on older ones does not. */
RF.webm = function () { return document.createElement('video').canPlayType('video/webm; codecs="vp9, opus"') === 'probably' ? 1 : ''; };

/* 30-watch.js */
/* Title page with the player. The <video> element plays HLS or MP4 by itself; where it cannot play HLS, RF.hls helps. */

RF.pages.watch = function (root, route) {
  var source = route.parts[1], item = route.parts[2];
  var details = null, order = [], episode = null, streams = [], stream = null;
  var mode = 'direct', audio = 0, dub = '', subtitle = -1, wantSeek = 0;
  /* Streams that have been tried converted, and those that did not play at all. */
  var tried = {}, broken = {}, again = false, ahead = {};
  var watched = {}, positions = {}, heart = null, checkTimer = null, lateTimer = null, video, helper = null, streamRequest = null, matches = [], series = [];
  var stage = RF.el('div.stage-in'), now = RF.el('div.now'), seasonBox = RF.el('section.seasons'), strip = RF.el('div.strip'), about = RF.el('div.about');
  /* On wide screens the episodes stand beside the player, otherwise below. */
  var drawer = RF.el('section.drawer'), layout = RF.el('div.watch', null, [
    RF.el('div.watch-main', null, [RF.el('div.stage', null, stage), now, seasonBox, strip, about]), drawer
  ]);

  root.appendChild(layout);

  /* ---- player ---- */

  video = RF.el('video', { id: 'rf-player', controls: 'controls', playsinline: '', 'webkit-playsinline': '', preload: 'metadata' });

  function message(children, picture) {
    var box = stage.querySelector('.stage-msg');
    if (box) { stage.removeChild(box); }
    if (!children) { return; }
    box = RF.el('div.stage-msg', null, [RF.el('div.veil'), RF.el('div.in', { role: 'status' }, children)]);
    if (picture) { box.style.backgroundImage = 'url("' + picture + '")'; }
    stage.appendChild(box);
  }

  function stopTranscode(sync) {
    var xhr;
    if (!sync) { RF.post('/api/transcode/stop', { client: RF.client }); return; }
    /* The page is going away; iOS 10 has no sendBeacon, and only a synchronous request still gets out. */
    try {
      xhr = new XMLHttpRequest();
      xhr.open('POST', '/api/transcode/stop', false);
      xhr.setRequestHeader('Content-Type', 'application/json');
      xhr.send(JSON.stringify({ client: RF.client }));
    } catch (e) { /* the server stops it after 45 seconds anyway */ }
  }

  function unload() {
    clearTimeout(checkTimer);
    clearTimeout(lateTimer);
    if (helper) { helper.stop(); helper = null; }
    video.pause();
    while (video.firstChild) { video.removeChild(video.firstChild); }
    video.removeAttribute('src');
    video.load();
  }

  function seek() {
    if (!wantSeek || !(video.duration > 0)) { return; }
    if (Math.abs(video.currentTime - wantSeek) > 4 && wantSeek < video.duration - 5) { video.currentTime = wantSeek; } else { wantSeek = 0; }
  }

  function showSubtitle() {
    var i;
    for (i = 0; i < video.textTracks.length; i++) { video.textTracks[i].mode = i === subtitle ? 'showing' : 'disabled'; }
  }

  function begin() {
    var promise;
    setTimeout(showSubtitle, 0);
    promise = video.play();
    /* Without a fresh tap iOS refuses to start; its own play button is visible then. */
    if (promise && promise['catch']) { promise['catch'](function () {}); }
    hurry();
  }

  /* No picture for this long means the server does not answer. A video that waits for a tap is not late, and
     converting takes longer. */
  function hurry() {
    clearTimeout(lateTimer);
    lateTimer = setTimeout(function () {
      if (stream && !video.paused && !video.ended && video.readyState < 3) { recover(stream.label + ' does not answer.', true); }
    }, mode === 'safe' ? 60000 : stream.works ? 15000 : 20000);
  }

  function play(next, nextMode, at) {
    var url, i, t, hls;
    if (stream && mode === 'safe' && (next !== stream || nextMode !== 'safe')) { stopTranscode(); }
    stream = next;
    mode = nextMode;
    wantSeek = at || 0;
    message(null);
    unload();
    if (!video.parentNode) { stage.appendChild(video); }
    url = mode === 'safe' ? stream.safe_url + RF.query({ client: RF.client, audio: audio, t: wantSeek ? Math.floor(wantSeek) : '' }) : stream.direct_url;
    hls = /\.m3u8/.test(url) && !RF.hls.own;
    if (hls && !RF.hls.helped) {
      message([RF.el('p', null, 'This browser cannot play HLS video. Open Rustflix in a current Firefox, Chrome, Edge or Safari.')]);
      return;
    }
    if (subtitle >= stream.subtitles.length) { subtitle = -1; }
    for (i = 0; i < stream.subtitles.length; i++) {
      t = stream.subtitles[i];
      video.appendChild(RF.el('track', { kind: 'subtitles', src: t.url, label: t.label, srclang: t.language || 'en' }));
    }
    if (hls) {
      helper = RF.hls.play(video, url, wantSeek, begin, function (silent) { recover(silent ? stream.label + ' does not answer.' : 'This stream does not play directly.', silent); });
    } else {
      video.src = url;
      video.load();
      begin();
    }
    controls();
  }

  function position() { return wantSeek || video.currentTime || 0; }

  /* The next server that may still play this, in the language chosen by hand if there was a choice. */
  function another() {
    return streams.filter(function (s) { return !broken[s.id] && s.works !== false && (!dub || !s.audio || s.audio === dub); })[0];
  }

  /* Playback failed. The PC can convert a stream that arrives but does not play here, once per stream. When that does not
     help, or nothing arrives at all (`silent`), the next server gets its turn. */
  function recover(why, silent) {
    var failed = stream, usedMode = mode, next, convert;
    if (!failed) { return; }
    convert = usedMode === 'direct' && failed.safe_url && !tried[failed.id];
    if (!convert || silent) {
      broken[failed.id] = true;
      next = another();
      if (next) {
        RF.toast((silent ? why : failed.label + ' does not play.') + ' Trying ' + next.label + '.');
        start(next, position());
        return;
      }
    }
    if (convert) {
      tried[failed.id] = true;
      RF.toast(why + ' Switching to Safe Transcode.');
      play(failed, 'safe', position());
      return;
    }
    message([RF.el('div.spin'), 'Checking what went wrong']);
    var url = usedMode === 'safe' ? failed.safe_url + RF.query({ client: RF.client, audio: audio }) : '/api/streams/' + failed.id + '/check';
    RF.get(url, null, RF.live(function (error, data) {
      if (stream !== failed) { return; }
      var text = error ? error.message : (data && data.problem) || 'The video stopped with an error.';
      message([
        RF.el('p', null, streams.length > 1 ? 'None of the servers plays this right now. ' + text : text),
        RF.el('button.btn', { type: 'button', onclick: function () { loadStreams(position()); } }, 'Try again')
      ]);
    }));
  }

  /* The video may have no sound at all, or sound this browser cannot play. Only the PC can tell. */
  function findSound() {
    var quiet = stream;
    if (tried[quiet.id] || !quiet.safe_url) { return; }
    RF.get('/api/streams/' + quiet.id + '/check', null, RF.live(function (error, data) {
      if (!error && stream === quiet && mode === 'direct' && data.details.audio.length) { recover('This browser cannot play the sound.'); }
    }));
  }

  video.onloadedmetadata = seek;
  video.oncanplay = seek;
  video.onwaiting = hurry;
  video.onplaying = function () {
    seek();
    clearTimeout(lateTimer);
    clearTimeout(checkTimer);
    /* Sound without a picture means the video codec is not supported. */
    checkTimer = setTimeout(function () {
      if (mode !== 'direct' || video.paused) { return; }
      if (video.videoWidth === 0) { recover('No picture.'); } else if (helper && helper.silent()) { findSound(); }
    }, 4000);
  };
  video.onerror = function () {
    /* The helper repairs what it can and reports the rest. */
    if (video.getAttribute('src') && !helper) { recover('This stream does not play directly.'); }
  };

  /* ---- progress ---- */

  function label(e) {
    if (!e) { return null; }
    /* Where every season is a title of its own, "S1" would contradict "Season 2" in the name. */
    var place = e.season === 0 ? 'Special ' : details.seasons.length > 1 ? 'S' + e.season + ' E' : 'Episode ';
    return place + e.number + (e.title ? ' · ' + e.title : '');
  }

  function progressBody(at, length, completed) {
    var c = details, picture = (episode && episode.thumbnail) || c.backdrop || c.poster, next = neighbour(1);
    return {
      source_id: source, item_id: item, episode_id: episode ? episode.id : '', episode_label: label(episode), title: c.title,
      poster_url: small(picture), media_type: c.media_type,
      position_secs: at, duration_secs: length, completed: completed,
      /* Continue Watching goes on with it as soon as this one is finished. */
      next: next ? { id: next.id, label: label(next), poster_url: small(next.thumbnail) } : null
    };
  }

  function small(picture) { return picture ? picture.replace('w=1280', 'w=480') : null; }

  /* Looks for the servers of the next episode while the end of this one still plays, so that it opens at once. */
  function prepare() {
    var next = neighbour(1), left = video.duration - video.currentTime, now = new Date().getTime(), known = next && ahead.id === next.id ? ahead : { tries: 0 };
    if (!next || !(left < Math.max(150, video.duration * 0.15))) { return; }
    /* When it did not work, there is still time for two more attempts. */
    if (known.id && !(known.error && known.tries < 3 && now - known.at > 20000)) { return; }
    ahead = { id: next.id, tries: known.tries + 1 };
    ahead.request = RF.get('/api/streams', { source: source, item: item, episode: next.id, webm: RF.webm() }, RF.live(function (error, list) {
      if (ahead.id !== next.id) { return; }
      ahead.request = null;
      ahead.error = error;
      ahead.list = list;
      ahead.at = new Date().getTime();
      if (ahead.wanted) { ahead.wanted(); }
    }));
  }

  function save(sync) {
    var length = video.duration, at = video.currentTime, body, xhr;
    /* Live channels have no end and nothing to resume. */
    if (!details || !stream || wantSeek || !(length > 0) || length === Infinity || at < 5) { return; }
    body = progressBody(at, length, video.ended);
    positions[body.episode_id] = at;
    if (length > 60 && at >= length * 0.93) { markWatched(body.episode_id); }
    if (sync) {
      try {
        xhr = new XMLHttpRequest();
        xhr.open('POST', '/api/progress', false);
        xhr.setRequestHeader('Content-Type', 'application/json');
        xhr.send(JSON.stringify(body));
      } catch (e) { /* the last heartbeat is at most 10 seconds old */ }
    } else {
      RF.post('/api/progress', body);
    }
  }

  function markWatched(id) {
    if (watched[id]) { return; }
    watched[id] = true;
    if (id) { drawEpisodes(); }
  }

  heart = setInterval(function () { if (!video.paused) { save(); prepare(); } }, 10000);
  video.onpause = function () { save(); };
  video.onended = function () {
    var next = neighbour(1);
    save();
    if (next) { choose(next, true); }
  };

  function leaving() {
    save(true);
    if (mode === 'safe' && stream) { stopTranscode(true); }
  }
  window.addEventListener('pagehide', leaving, false);

  /* ---- controls below the player ---- */

  function line(name, pills) {
    var box = RF.el('div.opts'), i;
    for (i = 0; i < pills.length; i++) { if (pills[i]) { box.appendChild(pills[i]); } }
    return RF.el('div.strip-line', null, [RF.el('span.label', null, name), box]);
  }

  function pill(text, on, action) {
    return RF.el('button.pill' + (on ? '.on' : ''), { type: 'button', 'aria-pressed': on ? 'true' : 'false', onclick: action }, text);
  }

  function kinds() {
    var found = {}, i;
    for (i = 0; i < streams.length; i++) { if (streams[i].audio) { found[streams[i].audio] = true; } }
    return found.sub && found.dub ? ['sub', 'dub'] : [];
  }

  function drawNow() {
    var next = neighbour(1);
    RF.clear(now);
    now.appendChild(RF.el('div.now-text', null, [RF.el('h1', null, details.title), RF.facts(details, label(episode))]));
    now.appendChild(RF.el('div.btns', null, [
      RF.listButton(details, details.in_my_list),
      next ? RF.el('button.btn', { type: 'button', onclick: function () { choose(next, true); } }, ['Next Episode', RF.icon('right')]) : null
    ]));
  }

  /* The server chosen by hand is the first choice for this source from now on, on every device. */
  function prefer(s) {
    if (s.favourite) { return; }
    RF.post('/api/streams/server', { source: source, label: s.label }, RF.live(function (error) {
      if (error) { return; }
      streams.forEach(function (x) { x.favourite = x.label === s.label; });
      controls();
      RF.toast(s.label + ' is now your default server');
    }));
  }

  function controls() {
    var servers = [], modes = [], subs = [], tracks = [], i, both = kinds();
    RF.clear(strip);
    if (!details) { return; }
    streams.forEach(function (s) {
      if (both.length && dub && s.audio && s.audio !== dub) { return; }
      var name = (s.favourite ? '★ ' : '') + s.label + (s.quality && s.label.indexOf(s.quality) < 0 ? ' ' + s.quality : '');
      servers.push(pill(name, s === stream, function () {
        prefer(s);
        broken = {};
        start(s, position());
      }));
    });
    for (i = 0; i < matches.length; i++) {
      servers.push(RF.link('a.pill', RF.watchPath(matches[i].source_id, matches[i].item_id), {}, 'On ' + matches[i].source_name));
    }
    if (servers.length) { strip.appendChild(line('Server', servers)); }
    if (stream) {
      if (stream.direct_url) {
        modes.push(pill('Direct Proxy (Fast)', mode === 'direct', function () { if (mode !== 'direct') { tried[stream.id] = true; play(stream, 'direct', position()); } }));
      }
      if (stream.safe_url) {
        modes.push(pill('Safe Transcode', mode === 'safe', function () { if (mode !== 'safe') { play(stream, 'safe', position()); } }));
      }
      strip.appendChild(line('Playback', modes));
      if (mode === 'safe' && stream.recommended === 'safe' && stream.reason) {
        strip.appendChild(RF.el('div.note', null, stream.reason + ', so the ' + RF.machine() + ' converts it while you watch.'));
      }
      if (stream.audio_tracks.length > 1 && stream.safe_url) {
        stream.audio_tracks.forEach(function (t) {
          tracks.push(pill(t.label, mode === 'safe' ? audio === t.index : t.index === 0, function () { audio = t.index; play(stream, 'safe', position()); }));
        });
        strip.appendChild(line('Sound', tracks));
      }
    }
    if (both.length) {
      strip.appendChild(line('Audio', both.map(function (k) {
        return pill(k === 'dub' ? 'Dub' : 'Sub', (dub || (stream && stream.audio)) === k, function () {
          var match = streams.filter(function (s) { return s.audio === k; })[0];
          dub = k;
          broken = {};
          if (match) { start(match, position()); }
        });
      })));
    }
    if (stream && stream.subtitles.length) {
      subs = [['-1', 'Off']];
      for (i = 0; i < stream.subtitles.length; i++) { subs.push([String(i), stream.subtitles[i].label]); }
      strip.appendChild(line('Subtitles', [RF.el('div.short', null, RF.select('Subtitles', subs, String(subtitle), function (v) {
        subtitle = parseInt(v, 10);
        RF.store.set('rf-sub', subtitle >= 0 ? (stream.subtitles[subtitle].language || '') : '');
        showSubtitle();
      }))]));
    }
  }

  /* ---- streams ---- */

  function start(s, at) {
    var preferred = (RF.settings && RF.settings.playback_mode) || 'auto', wanted;
    wanted = preferred === 'auto' ? s.recommended : preferred;
    if (wanted === 'safe' && !s.safe_url) { wanted = 'direct'; }
    if (wanted === 'direct' && !s.direct_url) { wanted = 'safe'; }
    if (!s.direct_url && !s.safe_url) {
      stream = s;
      unload();
      message([RF.el('p', null, (s.reason || 'This stream needs converting') + '. That needs FFmpeg on the ' + RF.machine() + '.')]);
      controls();
      return;
    }
    if (s !== stream) { audio = 0; }
    play(s, wanted, at);
  }

  function pickSubtitle(s) {
    var language = RF.store.get('rf-sub'), i;
    subtitle = -1;
    for (i = 0; language && i < s.subtitles.length; i++) { if (s.subtitles[i].language === language) { subtitle = i; return; } }
  }

  function loadStreams(at) {
    var ready = episode && ahead.id === episode.id ? ahead : {};
    if (streamRequest && streamRequest !== ready.request) { streamRequest.abort(); }
    if (ahead.request && ahead !== ready) { ahead.request.abort(); }
    streamRequest = ready.request || null;
    if (stream) { unload(); }
    streams = [];
    stream = null;
    tried = {};
    broken = {};
    message([RF.el('div.spin'), again ? 'The site did not answer. Trying once more.' : 'Finding streams. Some sites take up to 20 seconds.']);
    controls();
    function arrived(error, list) {
      var first;
      if (error) {
        /* Often a second attempt is all it takes. */
        if (!again && /upstream|timeout|http/.test(error.code)) {
          again = true;
          loadStreams(at);
          return;
        }
        again = false;
        message([RF.el('p', null, error.message), RF.el('button.btn', { type: 'button', onclick: function () { loadStreams(at); } }, 'Try again')]);
        controls();
        return;
      }
      again = false;
      streams = list;
      first = list.filter(function (s) { return dub && s.audio === dub; })[0] || list[0];
      pickSubtitle(first);
      start(first, at);
    }
    if (ready.request) {
      /* Already on its way. */
      ready.wanted = function () { streamRequest = null; ahead = {}; arrived(ready.error, ready.list); };
      return;
    }
    ahead = {};
    /* The addresses of some sites do not last long. */
    if (ready.list && new Date().getTime() - ready.at < 600000) { arrived(null, ready.list); return; }
    streamRequest = RF.get('/api/streams', { source: source, item: item, episode: episode ? episode.id : '', webm: RF.webm() }, RF.live(function (error, list) {
      streamRequest = null;
      arrived(error, list);
    }));
  }

  /* ---- episodes ---- */

  function neighbour(step) {
    var i;
    for (i = 0; episode && i < order.length; i++) { if (order[i] === episode) { return order[i + step] || null; } }
    return null;
  }

  function resumeAt() {
    var id = episode ? episode.id : '';
    return watched[id] ? 0 : positions[id] || 0;
  }

  function idle() {
    var at = resumeAt();
    message(RF.el('button.start', { type: 'button', onclick: function () { loadStreams(resumeAt()); } }, [
      RF.el('span.disc', null, RF.icon('play')), RF.el('span', null, at > 5 ? 'Resume at ' + RF.time(at) : 'Play' + (episode ? ' ' + label(episode) : ''))
    ]), details.backdrop || RF.sized(details.poster, 64));
  }

  function choose(next, startNow) {
    save();
    episode = next;
    season = next.season;
    range = Math.floor(inSeason().indexOf(next) / 60);
    again = false;
    history.replaceState(history.state, '', RF.watchPath(source, item) + RF.query({ ep: next.id }));
    drawNow();
    drawSeasons();
    drawEpisodes();
    if (startNow) { loadStreams(resumeAt()); }
  }

  var season = 1, range = 0;

  function inSeason() { return order.filter(function (e) { return e.season === season; }); }

  /* `go` is the address of another title, or what to do for a season inside this one. */
  function seasonCard(name, picture, on, go) {
    var inner = [picture ? RF.el('img', { src: picture, alt: '', onerror: function () { this.style.visibility = 'hidden'; } }) : null, RF.el('b', null, name)];
    var attrs = { 'aria-current': on ? 'true' : null }, spec = on ? '.season.on' : '.season';
    if (typeof go === 'string') { return RF.link('a' + spec, go, attrs, inner); }
    attrs.type = 'button';
    attrs.onclick = go;
    return RF.el('button' + spec, attrs, inner);
  }

  /* Some sources keep all seasons in one title; many list each season, OVA and film as a title of its own. */
  function drawSeasons() {
    var row = RF.el('div.row'), head = RF.el('div.shelf-head', null, [RF.el('h2', null, 'Seasons'), RF.arrow(row, 'Seasons', -1), RF.arrow(row, 'Seasons', 1)]);
    var old = seasonBox.querySelector('.row'), at = old ? old.scrollLeft : 0, on, left;
    if (details.seasons.length > 1) {
      details.seasons.forEach(function (s) {
        var first = s.episodes[0];
        row.appendChild(seasonCard(s.title, (first && first.thumbnail) || details.poster, s.number === season, function () {
          season = s.number;
          range = 0;
          drawSeasons();
          drawEpisodes();
          /* Below the player on the iPad, so bring them into view. */
          if (drawer.offsetTop > seasonBox.offsetTop) { window.scrollTo(0, drawer.offsetTop - 84); }
        }));
      });
    } else {
      series.forEach(function (e) { row.appendChild(seasonCard(e.label, e.poster, e.current, RF.watchPath(source, e.item_id))); });
    }
    RF.clear(seasonBox);
    if (row.childNodes.length < 2) { return; }
    seasonBox.appendChild(head);
    seasonBox.appendChild(row);
    if (row.scrollWidth <= row.clientWidth + 4) { head.className += ' fits'; } else { RF.pull(row); }
    on = row.querySelector('.on');
    /* The row stays where it was, unless the open season would be out of sight. */
    left = on ? on.offsetLeft - row.offsetLeft : at;
    row.scrollLeft = on && (left < at || left + on.offsetWidth > at + row.clientWidth) ? left - 60 : at;
  }

  function drawEpisodes() {
    var list, head, grid, ranges = [], i;
    RF.clear(drawer);
    if (!details || !details.seasons.length) { return; }
    list = inSeason();
    head = RF.el('div.ep-head', null, RF.el('h2', null, 'Episodes'));
    if (list.length > 60) {
      for (i = 0; i * 60 < list.length; i++) { ranges.push([String(i), list[i * 60].number + '–' + list[Math.min(list.length, (i + 1) * 60) - 1].number]); }
      head.appendChild(RF.el('div', { style: 'margin-right:10px' }, RF.select('Episode range', ranges, String(range), function (v) { range = parseInt(v, 10); drawEpisodes(); })));
      list = list.slice(range * 60, (range + 1) * 60);
    }
    grid = RF.el('div.eps');
    list.forEach(function (e) {
      var name = 'Episode ' + e.number, state = watched[e.id] ? 'Watched' : positions[e.id] > 5 ? 'Stopped at ' + RF.time(positions[e.id]) : '';
      grid.appendChild(RF.el('button.ep' + (e === episode ? '.on' : ''), {
        type: 'button', 'aria-label': [name, e.title, state].filter(function (x) { return !!x; }).join(', '), 'aria-current': e === episode ? 'true' : null,
        onclick: function () {
          choose(e, true);
          /* On a phone the video stays in view by itself. */
          if (stage.getBoundingClientRect().top < 0) { window.scrollTo(0, 0); }
        }
      }, RF.el('span.ep-in' + (e.thumbnail ? '.pic' : ''), null, [
        e.thumbnail ? RF.el('img', { src: e.thumbnail, alt: '', onerror: function () { this.style.visibility = 'hidden'; } }) : RF.el('span.no', null, e.number),
        RF.el('span.ep-text', null, [RF.el('b', null, e.title || name), RF.el('em', null, e.title && e.thumbnail ? name + (state ? ' · ' + state : '') : state)]),
        watched[e.id] ? RF.el('i.tick', null, RF.icon('check')) : null
      ])));
    });
    drawer.appendChild(head);
    drawer.appendChild(grid);
    /* Beside the player the list scrolls by itself; show where we are. */
    if (grid.scrollHeight > grid.clientHeight + 4 && grid.querySelector('.on')) { grid.scrollTop = grid.querySelector('.on').offsetTop - 90; }
  }

  /* ---- title information ---- */

  function drawAbout() {
    var genres = RF.el('div'), text = RF.el('div.about-text'), i;
    for (i = 0; i < details.genres.length; i++) { genres.appendChild(RF.el('span.tag', null, details.genres[i])); }
    if (details.synopsis) { text.appendChild(RF.el('p', null, details.synopsis)); }
    if (details.genres.length) { text.appendChild(genres); }
    if (details.cast.length) { text.appendChild(RF.el('p.muted', null, 'With ' + details.cast.join(', '))); }
    RF.clear(about);
    if (text.firstChild) {
      about.appendChild(RF.el('div.about-side', null, RF.picture(details.poster, details.title)));
      about.appendChild(text);
    }
    if (details.related.length) {
      root.appendChild(RF.shelf('More from ' + details.source_name, details.related, function (c) { return RF.card(c, false); }));
    }
  }

  function keys(e) {
    var tag = document.activeElement ? document.activeElement.tagName : '';
    if (!stream || /INPUT|SELECT|TEXTAREA|BUTTON|A|VIDEO/.test(tag) || e.ctrlKey || e.metaKey) { return; }
    if (e.keyCode === 32) { if (video.paused) { video.play(); } else { video.pause(); } }
    else if (e.keyCode === 37) { video.currentTime = Math.max(0, video.currentTime - 10); }
    else if (e.keyCode === 39) { video.currentTime = video.currentTime + 10; }
    else if (e.keyCode === 78 && neighbour(1)) { choose(neighbour(1), true); }
    else { return; }
    e.preventDefault();
  }
  document.addEventListener('keydown', keys, false);

  RF.leave = function () {
    save();
    clearInterval(heart);
    clearTimeout(checkTimer);
    window.removeEventListener('pagehide', leaving, false);
    document.removeEventListener('keydown', keys, false);
    clearTimeout(lateTimer);
    if (streamRequest) { streamRequest.abort(); }
    if (ahead.request) { ahead.request.abort(); }
    if (mode === 'safe' && stream) { stopTranscode(); }
    stream = null;
    video.onerror = null;
    unload();
  };

  function open() {
    /* Fetched now, so it does not delay the start of the video. */
    if (RF.hls.helped) { RF.hls.load(function () {}); }
    message([RF.el('div.spin'), 'Loading']);
    RF.get('/api/details', { source: source, item: item }, RF.live(function (error, data) {
      var i, j, p, wanted, last;
      if (error) { message(null); RF.clear(about).appendChild(RF.failure(error, open)); return; }
      details = data;
      document.title = data.title + ' – Rustflix';
      for (i = 0; i < data.seasons.length; i++) {
        for (j = 0; j < data.seasons[i].episodes.length; j++) {
          data.seasons[i].episodes[j].season = data.seasons[i].number;
          order.push(data.seasons[i].episodes[j]);
        }
      }
      for (i = 0; i < data.progress.length; i++) {
        p = data.progress[i];
        positions[p.episode_id] = p.position_secs;
        if (p.completed) { watched[p.episode_id] = true; }
      }
      wanted = route.params.ep || (data.progress[0] ? data.progress[0].episode_id : '');
      for (i = 0; i < order.length; i++) { if (order[i].id === wanted) { episode = order[i]; } }
      if (!episode && order.length) { episode = order[0]; }
      /* Finished the last one? Offer the one after it. */
      last = episode && watched[episode.id] && !route.params.ep ? neighbour(1) : null;
      if (last) { episode = last; }
      if (episode) { season = episode.season; range = Math.floor(inSeason().indexOf(episode) / 60); }
      RF.light(data.poster || data.backdrop);
      if (!order.length) { layout.className = 'watch solo'; }
      drawNow();
      drawSeasons();
      drawAbout();
      drawEpisodes();
      controls();
      if (route.params.play) {
        history.replaceState(history.state, '', RF.watchPath(source, item) + RF.query({ ep: episode ? episode.id : '' }));
        loadStreams(resumeAt());
      } else {
        idle();
      }
      if (data.seasons.length < 2) {
        RF.get('/api/seasons', { source: source, item: item }, RF.live(function (problem, found) {
          if (!problem && found.length > 1) { series = found; drawSeasons(); }
        }));
      }
      RF.get('/api/crossmatch', { source: source, title: data.title, year: data.year }, RF.live(function (problem, found) {
        if (!problem && found.length) { matches = found; controls(); }
      }));
    }));
  }
  open();
};

/* 35-qr.js */
/* QR codes for web addresses, so another device only has to look at the screen. Written after ISO 18004: byte mode, error
   correction M, versions 1 to 6. That is enough for 106 characters. */
RF.qr = function (text) {
  /* Of each version: bytes for the content, correction bytes per block, blocks. */
  var KINDS = [[16, 10, 1], [28, 16, 1], [44, 26, 1], [64, 18, 2], [86, 24, 2], [108, 16, 4]];
  var version = 0, exp = [], log = [], bits = [], data = [], blocks = [], checks = [], all = [], cells = [], fixed = [], path = '';
  var kind, size, share, value, i, j, k, x, y, at;

  /* ---- arithmetic in the field of 256 elements ---- */
  value = 1;
  for (i = 0; i < 255; i++) {
    exp[i] = value;
    log[value] = i;
    value = value * 2 ^ (value > 127 ? 285 : 0);
  }
  function times(a, b) { return a && b ? exp[(log[a] + log[b]) % 255] : 0; }

  /* The remainder of the block divided by the generator polynomial. */
  function correction(block, n) {
    var gen = [1], rest = [], a, b, first;
    for (a = 0; a < n; a++) {
      gen.push(0);
      for (b = gen.length - 1; b > 0; b--) { gen[b] ^= times(gen[b - 1], exp[a]); }
      rest.push(0);
    }
    for (a = 0; a < block.length; a++) {
      first = block[a] ^ rest.shift();
      rest.push(0);
      for (b = 0; b < n; b++) { rest[b] ^= times(gen[b + 1], first); }
    }
    return rest;
  }

  /* ---- content ---- */
  function put(number, count) { while (count > 0) { count--; bits.push(number >> count & 1); } }
  while (version < 6 && KINDS[version][0] - 2 < text.length) { version++; }
  if (version === 6) { return null; }
  kind = KINDS[version];
  put(4, 4);
  put(text.length, 8);
  for (i = 0; i < text.length; i++) { put(text.charCodeAt(i) & 255, 8); }
  put(0, Math.min(4, kind[0] * 8 - bits.length));
  while (bits.length % 8) { bits.push(0); }
  for (i = 0; i < bits.length; i += 8) {
    value = 0;
    for (j = 0; j < 8; j++) { value = value * 2 + bits[i + j]; }
    data.push(value);
  }
  for (i = 0; data.length < kind[0]; i++) { data.push(i % 2 ? 17 : 236); }
  share = kind[0] / kind[2];
  for (i = 0; i < kind[2]; i++) {
    blocks.push(data.slice(i * share, (i + 1) * share));
    checks.push(correction(blocks[i], kind[1]));
  }
  for (j = 0; j < share; j++) { for (i = 0; i < blocks.length; i++) { all.push(blocks[i][j]); } }
  for (j = 0; j < kind[1]; j++) { for (i = 0; i < checks.length; i++) { all.push(checks[i][j]); } }

  /* ---- the fixed patterns ---- */
  size = 21 + version * 4;
  for (y = 0; y < size; y++) { cells.push([]); fixed.push([]); }
  function set(cx, cy, dark) {
    if (cx >= 0 && cy >= 0 && cx < size && cy < size) { cells[cy][cx] = dark ? 1 : 0; fixed[cy][cx] = true; }
  }
  function square(cx, cy, reach, light) {
    var dx, dy, ring;
    for (dy = -reach; dy <= reach; dy++) {
      for (dx = -reach; dx <= reach; dx++) {
        ring = Math.max(Math.abs(dx), Math.abs(dy));
        set(cx + dx, cy + dy, light.indexOf(ring) < 0);
      }
    }
  }
  for (i = 0; i < size; i++) { set(i, 6, i % 2 === 0); set(6, i, i % 2 === 0); }
  square(3, 3, 4, [2, 4]);
  square(size - 4, 3, 4, [2, 4]);
  square(3, size - 4, 4, [2, 4]);
  if (version) { square(size - 7, size - 7, 2, [1]); }
  /* Correction M with mask 0, protected by a code of its own. */
  value = 0;
  for (i = 0; i < 10; i++) { value = value << 1 ^ (value >> 9) * 0x537; }
  value = value ^ 0x5412;
  function format(n) { return value >> n & 1; }
  for (i = 0; i < 6; i++) { set(8, i, format(i)); }
  set(8, 7, format(6));
  set(8, 8, format(7));
  set(7, 8, format(8));
  for (i = 9; i < 15; i++) { set(14 - i, 8, format(i)); }
  for (i = 0; i < 8; i++) { set(size - 1 - i, 8, format(i)); }
  for (i = 8; i < 15; i++) { set(8, size - 15 + i, format(i)); }
  set(8, size - 8, 1);

  /* ---- the content, in columns of two from the right, up and down ---- */
  at = 0;
  for (i = size - 1; i > 0; i -= 2) {
    if (i === 6) { i = 5; }
    for (j = 0; j < size; j++) {
      for (k = 0; k < 2; k++) {
        x = i - k;
        y = i + 1 & 2 ? j : size - 1 - j;
        if (fixed[y][x]) { continue; }
        value = at < all.length * 8 ? all[at >> 3] >> 7 - (at & 7) & 1 : 0;
        cells[y][x] = value ^ ((x + y) % 2 ? 0 : 1);
        at++;
      }
    }
  }

  /* One path for all dark cells, with the light border that cameras need. */
  for (y = 0; y < size; y++) {
    for (x = 0; x < size; x++) {
      if (!cells[y][x]) { continue; }
      for (k = 1; cells[y][x + k]; k++) { /* as wide as it goes */ }
      path += 'M' + (x + 4) + ' ' + (y + 4) + 'h' + k + 'v1h-' + k + 'z';
      x += k;
    }
  }
  return RF.draw('0 0 ' + (size + 8) + ' ' + (size + 8), 'qr', [['path', { d: path }]]);
};

/* 40-settings.js */
/* Settings: Connections, Local Folders, Devices, Playback, Diagnostics. Others' Connections has a file of its own. */

RF.loadSettings = function (done) {
  RF.get('/api/settings', null, function (error, data) {
    if (!error) {
      RF.settings = data;
      window.rfShowErrors = data.debug_overlay;
      RF.store.set('rf-debug', data.debug_overlay ? '1' : '');
    }
    done(error);
  });
};

RF.pages.settings = function (root, route) {
  var tab = route.parts[1] || 'connections';
  var tabs = [
    ['connections', 'Connections', 'plug'], ['others', 'Others’ Connections', 'people'], ['folders', 'Local Folders', 'folder'],
    ['devices', 'Devices', 'screens'], ['playback', 'Playback', 'screen'], ['diagnostics', 'Diagnostics', 'pulse']
  ];
  var body = RF.el('div.pane'), bar = RF.el('nav.subtabs', { 'aria-label': 'Settings' }), i;
  for (i = 0; i < tabs.length; i++) {
    bar.appendChild(RF.link('a.pill' + (tabs[i][0] === tab ? '.on' : ''), '/settings/' + tabs[i][0], {}, [RF.icon(tabs[i][2]), tabs[i][1]]));
    if (tabs[i][0] === tab) { bar.lastChild.setAttribute('aria-current', 'page'); }
  }
  root.appendChild(RF.el('div.wrap.settings', null, [RF.el('h1.title', null, 'Settings'), RF.el('div.split', null, [bar, body])]));
  /* On a phone the row of tabs is wider than the screen. */
  if (bar.querySelector('.on')) { bar.scrollLeft = bar.querySelector('.on').offsetLeft - 60; }
  body.appendChild(RF.loading());
  RF.loadSettings(RF.live(function (error) {
    RF.clear(body);
    if (error) { body.appendChild(RF.failure(error, function () { RF.render(); })); return; }
    (RF.tabs[tab] || RF.tabs.connections)(body);
  }));
};

RF.tabs = {};

RF.field = function (label, input, hint) {
  RF.fieldId = (RF.fieldId || 0) + 1;
  if (!input.id) { input.id = 'f' + RF.fieldId; }
  return RF.el('div.field', null, [RF.el('label', { 'for': input.id }, label), input, hint ? RF.el('div.hint', null, hint) : null]);
};

RF.checkbox = function (label, on, change) {
  var box = RF.el('input', { type: 'checkbox', checked: !!on });
  box.onchange = function () { if (change) { change(box.checked); } };
  var row = RF.el('label.check', null, [box, RF.el('span', null, label)]);
  row.box = box;
  return row;
};

/* Runs a request with its button disabled, so a double tap does not send it twice. */
RF.busy = function (button, text, work) {
  var old = button.textContent;
  button.disabled = true;
  button.textContent = text;
  work(function () {
    button.disabled = false;
    button.textContent = old;
  });
};

/* A second tap confirms; iOS 10 shows confirm() poorly in home screen apps. */
RF.confirmButton = function (label, question, action) {
  var armed = false, button = RF.el('button.btn.small.danger', { type: 'button' }, label);
  button.onclick = function () {
    if (armed) { action(button); return; }
    armed = true;
    button.textContent = question;
    setTimeout(function () { armed = false; button.textContent = label; }, 4000);
  };
  return button;
};

RF.parseHeaders = function (text) {
  var out = {}, lines = text.split('\n'), i, at;
  for (i = 0; i < lines.length; i++) {
    at = lines[i].indexOf(':');
    if (at > 0) { out[lines[i].slice(0, at).replace(/^\s+|\s+$/g, '')] = lines[i].slice(at + 1).replace(/^\s+|\s+$/g, ''); }
  }
  return out;
};

/* The first letter of a source as its badge. */
RF.mono = function (name) { return RF.el('i.mono', { 'aria-hidden': 'true' }, name.charAt(0).toUpperCase()); };

/* ---- Connections ---- */

RF.tabs.connections = function (root) {
  var list = RF.el('div'), top = RF.el('div'), work = RF.el('div');
  root.appendChild(top);
  root.appendChild(work);
  root.appendChild(list);

  function gate() {
    var ok = RF.checkbox('I understand and add external sources at my own risk.', false, function (on) { button.disabled = !on; });
    var button = RF.el('button.btn.main', { type: 'button', disabled: true }, 'Accept and continue');
    button.onclick = function () {
      RF.post('/api/connections/accept-risk', {}, function (error, data) {
        if (error) { RF.toast(error.message); return; }
        RF.settings.risk_accepted = data.risk_accepted;
        head();
      });
    };
    return RF.el('section.panel', null, [
      RF.el('h2', null, 'Add external sources at your own risk'),
      RF.el('p', null, 'Rustflix comes without any content, websites or streams. Websites and APIs you connect are your own choice and responsibility: only add sources you are allowed to use.'),
      RF.el('p', null, 'All requests are made by this ' + RF.machine() + ', from your internet connection. Local folders do not need this step.'),
      ok, RF.el('div', { style: 'margin-top:12px' }, button)
    ]);
  }

  function head() {
    RF.clear(top);
    if (!RF.settings.risk_accepted) { top.appendChild(gate()); return; }
    top.appendChild(RF.el('div.btns.two', null, [
      RF.el('button.btn.main', { type: 'button', onclick: add }, [RF.icon('plus'), 'Add Connection']),
      RF.el('button.btn', { type: 'button', onclick: importForm }, 'Import blueprint')
    ]));
  }

  function health(status) {
    var kind = !status ? '' : status.indexOf('Online') === 0 ? '.ok' : status === 'Needs Sniffer' ? '.warn' : '.bad';
    return RF.el('span.health' + kind, null, status || 'Not tested yet');
  }

  function draw() {
    RF.get('/api/connections', null, RF.live(function (error, rows) {
      RF.clear(list);
      if (error) { list.appendChild(RF.failure(error, draw)); return; }
      if (!rows.length) {
        list.appendChild(RF.el('div.empty', null, RF.settings.risk_accepted ? 'No connections yet. Add a website, a Stremio add-on, an M3U playlist or a JSON API.' : 'No connections yet.'));
      }
      rows.forEach(function (c) { list.appendChild(row(c)); });
    }));
  }

  function row(c) {
    var pill = RF.el('div', null, health(c.last_status));
    var enabled = RF.checkbox(' ', c.enabled, function (on) {
      RF.request('PUT', '/api/connections/' + c.id, { enabled: on }, function (error) { RF.toast(error ? error.message : c.name + (on ? ' is on' : ' is off')); });
    });
    var test = RF.el('button.btn.small', { type: 'button' }, 'Re-test');
    test.onclick = function () {
      RF.busy(test, 'Testing', function (done) {
        RF.post('/api/connections/' + c.id + '/check', {}, function (error, data) {
          done();
          RF.clear(pill).appendChild(health(error ? 'Error: ' + error.message : data.status));
        });
      });
    };
    enabled.className += ' switch';
    enabled.box.setAttribute('aria-label', c.name + ' is on');
    return RF.el('section.panel', null, [
      RF.el('div.conn', null, [
        RF.mono(c.name), RF.el('div.who', null, [RF.el('b', null, c.name), RF.el('span.muted', null, (RF.kinds[c.kind] || c.kind) + ' · ' + c.base_url), pill]),
        enabled,
        RF.el('div.btns', null, [
          test,
          RF.el('button.btn.small', { type: 'button', onclick: function () { editor({ id: c.id, kind: c.kind, name: c.name, blueprint: c.blueprint, notes: [] }); window.scrollTo(0, 0); } }, 'Edit'),
          RF.el('button.btn.small', { type: 'button', onclick: function () { exportForm(c); window.scrollTo(0, 0); } }, 'Export'),
          RF.confirmButton('Delete', 'Tap again to delete', function () {
            RF.request('DELETE', '/api/connections/' + c.id, null, function (error) { if (error) { RF.toast(error.message); } else { draw(); } });
          })
        ])
      ])
    ]);
  }

  function close() { RF.clear(work); }

  function exportForm(c) {
    RF.get('/api/connections/' + c.id + '/export', null, function (error, data) {
      if (error) { RF.toast(error.message); return; }
      var text = RF.el('textarea.input', { readonly: 'readonly', value: JSON.stringify(data, null, 2), spellcheck: 'false' });
      RF.clear(work).appendChild(RF.el('section.panel', null, [
        RF.el('h2', null, 'Export ' + c.name),
        RF.el('p', null, 'Copy this text to share or back up the connection. Cookies and access keys are left out.'),
        RF.field('Blueprint', text),
        RF.el('div.btns', null, [
          RF.el('button.btn', { type: 'button', onclick: function () { text.focus(); text.setSelectionRange(0, text.value.length); } }, 'Select all'),
          RF.el('a.btn', { href: '/api/connections/' + c.id + '/export', download: '' }, 'Download file'),
          RF.el('button.btn', { type: 'button', onclick: close }, 'Close')
        ])
      ]));
    });
  }

  function importForm() {
    var text = RF.el('textarea.input', { spellcheck: 'false', autocapitalize: 'off', placeholder: '{ "rustflix_connection": 1, ... }' });
    var file = RF.el('input', { type: 'file', accept: '.json,application/json', 'aria-label': 'Blueprint file' });
    file.onchange = function () {
      var reader = new FileReader();
      reader.onload = function () { text.value = reader.result; };
      if (file.files[0]) { reader.readAsText(file.files[0]); }
    };
    RF.clear(work).appendChild(RF.el('section.panel', null, [
      RF.el('h2', null, 'Import a blueprint'),
      RF.el('p', null, 'Paste an exported connection or choose its file. You can test it before saving.'),
      RF.field('Blueprint', text), RF.el('div.field', null, file),
      RF.el('div.btns', null, [
        RF.el('button.btn.main', { type: 'button', onclick: function () {
          var data;
          try { data = JSON.parse(text.value); } catch (e) { RF.toast('This is not valid JSON.'); return; }
          if (!data.blueprint) { data = { kind: 'site', name: data.display_name || '', blueprint: data }; }
          editor({ kind: data.kind || 'site', name: data.name || '', blueprint: data.blueprint, notes: [] });
        } }, 'Continue'),
        RF.el('button.btn', { type: 'button', onclick: close }, 'Cancel')
      ])
    ]));
  }

  function add() {
    var kind = 'auto', report = RF.el('div');
    var url = RF.el('input.input', { type: 'url', placeholder: 'https://example.com', autocorrect: 'off', autocapitalize: 'off', spellcheck: 'false' });
    var headers = RF.el('textarea.input', { style: 'min-height:80px', placeholder: 'Referer: https://example.com/', spellcheck: 'false', autocapitalize: 'off' });
    var lan = RF.checkbox('Allow LAN addresses (only for a server in your own home)', false);
    var button = RF.el('button.btn.main', { type: 'submit' }, 'Inspect & Build API');
    var type = RF.select('Type', [['auto', 'Detect automatically'], ['site', 'Website or JSON API'], ['stremio', 'Stremio add-on (manifest.json)'], ['m3u', 'M3U playlist']], kind, function (v) { kind = v; });
    var form = RF.el('form', null, [
      RF.field('Address', url, 'A website, a manifest.json, an .m3u playlist or a JSON API.'),
      RF.field('Type', type),
      RF.field('Extra headers (optional)', headers, 'One per line, for example Referer, User-Agent or Cookie.'),
      lan,
      RF.el('div.btns', { style: 'margin-top:12px' }, [button, RF.el('button.btn', { type: 'button', onclick: close }, 'Cancel')])
    ]);
    form.onsubmit = function (e) {
      e.preventDefault();
      if (!url.value) { url.focus(); return; }
      RF.clear(report);
      RF.busy(button, 'Inspecting', function (done) {
        RF.post('/api/connections/inspect', { url: url.value, headers: RF.parseHeaders(headers.value), allow_private_network: lan.box.checked }, RF.live(function (error, data) {
          done();
          var draft = { kind: kind === 'auto' ? 'site' : kind, name: '', notes: [], blueprint: { version: 1, base_url: url.value, display_name: '', media_types: ['movie', 'tv'], headers: RF.parseHeaders(headers.value), allow_private_network: lan.box.checked } };
          if (error) {
            report.appendChild(RF.el('div.note', { role: 'alert', style: 'margin-top:12px' }, error.message));
            report.appendChild(RF.el('button.btn.small', { type: 'button', onclick: function () { editor(draft); } }, 'Fill in by hand'));
            return;
          }
          if (kind !== 'auto' && kind !== data.kind) { data.notes.unshift('This looks like a different type than the one you chose, so the detected type is used.'); }
          editor(data);
        }));
      });
    };
    RF.clear(work).appendChild(RF.el('section.panel', null, [RF.el('h2', null, 'Add a connection'), form, report]));
    url.focus();
  }

  /* Blueprint editor with the Live Test Console. */
  function editor(draft) {
    var name = RF.el('input.input', { type: 'text', value: draft.name || '', maxlength: '60' });
    var text = RF.el('textarea.input', { spellcheck: 'false', autocapitalize: 'off', autocorrect: 'off', value: JSON.stringify(draft.blueprint, null, 2) });
    var query = RF.el('input.input', { type: 'text', value: 'love' });
    var item = RF.el('input.input', { type: 'text', autocapitalize: 'off', autocorrect: 'off', placeholder: 'Filled in by Test Home' });
    var episode = RF.el('input.input', { type: 'text', autocapitalize: 'off', autocorrect: 'off', placeholder: 'Filled in by Test Details' });
    var out = RF.el('pre.console', { role: 'log' }, 'Run a test to see what the blueprint extracts.');
    var notes = RF.el('ul.notes'), preview = RF.el('div'), i, saveButton;
    for (i = 0; i < draft.notes.length; i++) { notes.appendChild(RF.el('li', null, draft.notes[i])); }
    if (draft.preview && draft.preview.length) {
      preview.appendChild(RF.shelf('Preview', draft.preview, function (c) {
        return RF.el('div.card', null, [RF.picture(c.poster, c.title), RF.el('span.name', null, c.title), RF.el('span.sub', null, c.id)]);
      }));
    }

    function read() {
      try { return JSON.parse(text.value); } catch (e) { RF.toast('The blueprint is not valid JSON: ' + e.message); return null; }
    }

    function print(line) { RF.clear(out).appendChild(document.createTextNode(line)); }

    function many(n, word) { return n + ' ' + word + (n === 1 ? '' : 's'); }

    function summary(action, data) {
      var first, titles = 0, k;
      if (action === 'home') {
        for (k = 0; k < data.shelves.length; k++) { titles += data.shelves[k].items.length; }
        first = data.shelves[0] && data.shelves[0].items[0];
        if (first) { item.value = first.id; episode.value = ''; }
        return many(titles, 'title') + ' in ' + data.shelves.length + (data.shelves.length === 1 ? ' shelf' : ' shelves');
      }
      if (action === 'search') {
        if (data.items[0]) { item.value = data.items[0].id; episode.value = ''; }
        return many(data.items.length, 'result');
      }
      if (action === 'details') {
        first = data.seasons[0] && data.seasons[0].episodes[0];
        episode.value = first ? first.id : '';
        return data.title + ', ' + many(data.seasons.length, 'season');
      }
      return many(data.length, 'stream');
    }

    function test(action, label) {
      var button = RF.el('button.btn.small', { type: 'button' }, label);
      button.onclick = function () {
        var blueprint = read();
        if (!blueprint) { return; }
        if ((action === 'details' || action === 'stream') && !item.value) { RF.toast('Run Test Home first, or enter an item id.'); return; }
        print('Running ' + label + '…');
        RF.busy(button, 'Running', function (done) {
          RF.post('/api/connections/test', { kind: draft.kind, blueprint: blueprint, action: action, query: query.value, item: item.value, episode: episode.value }, function (error, r) {
            var json;
            done();
            if (error || !r.ok) { print('FAILED' + (r ? ' after ' + r.ms + ' ms' : '') + '\n' + (error ? error.message : r.message)); return; }
            json = JSON.stringify(r.data, function (key, value) {
              return value === null || value === '' || (value && value.length === 0) ? undefined : value;
            }, 2);
            /* A long text layer alone can make iPad 4 reload the page. */
            print('OK in ' + r.ms + ' ms: ' + summary(action, r.data) + '\n\n' + (json.length > 12000 ? json.slice(0, 12000) + '\n… shortened' : json));
          });
        });
      };
      return button;
    }

    saveButton = RF.el('button.btn.main', { type: 'button' }, draft.id ? 'Save changes' : 'Save connection');
    saveButton.onclick = function () {
      var blueprint = read(), body;
      if (!blueprint) { return; }
      body = { kind: draft.kind, name: name.value, blueprint: blueprint };
      RF.busy(saveButton, 'Saving', function (done) {
        RF.request(draft.id ? 'PUT' : 'POST', '/api/connections' + (draft.id ? '/' + draft.id : ''), body, function (error) {
          done();
          if (error) { RF.toast(error.message); return; }
          RF.toast('Connection saved');
          close();
          draw();
          setTimeout(RF.live(draw), 4000);
        });
      });
    };

    RF.clear(work).appendChild(RF.el('section.panel', null, [
      RF.el('h2', null, draft.id ? 'Edit ' + draft.name : 'New connection'),
      notes, preview, RF.field('Name', name),
      RF.field('Connection Blueprint', text, draft.kind === 'site' ? 'Every rule can be changed. The README lists all fields.' : 'This type only needs base_url and, if required, headers.'),
      RF.el('h2', { style: 'margin:20px 0 10px' }, 'Live Test Console'),
      RF.el('div.half', null, [
        RF.el('div', null, RF.field('Search text', query)), RF.el('div', null, RF.field('Item id', item)), RF.el('div', null, RF.field('Episode id', episode))
      ]),
      RF.el('div.btns', null, [test('home', 'Test Home'), test('search', 'Test Search'), test('details', 'Test Details'), test('stream', 'Test Stream')]),
      out,
      RF.el('div.btns', { style: 'margin-top:16px' }, [saveButton, RF.el('button.btn', { type: 'button', onclick: close }, 'Cancel')])
    ]));
  }

  head();
  draw();
};

/* ---- Local folders ---- */

RF.tabs.folders = function (root) {
  var local = RF.settings.on_this_pc, machine = RF.machine();
  var path = RF.el('input.input', { type: 'text', placeholder: machine === 'phone' ? '/storage/emulated/0/Movies' : 'D:\\Videos\\Movies', autocorrect: 'off', autocapitalize: 'off', spellcheck: 'false' });
  var name = RF.el('input.input', { type: 'text', maxlength: '60', placeholder: 'Folder name' });
  var type = 'movie', list = RF.el('div'), picker = RF.el('div');
  var button = RF.el('button.btn.main', { type: 'submit' }, 'Add folder');
  var form = RF.el('form', null, [
    picker,
    RF.field('Folder on the ' + machine, path, local ? '' : 'Type the full path. Browsing folders works only on the ' + machine + ' itself.'),
    RF.el('div.half', null, [
      RF.el('div', null, RF.field('Contains', RF.select('Contains', [['movie', 'Movies'], ['tv', 'TV Shows'], ['anime', 'Anime']], type, function (v) { type = v; }))),
      RF.el('div', null, RF.field('Name (optional)', name))
    ]),
    RF.el('div.btns', null, button)
  ]);

  /* The folders inside `at`; '' is where browsing starts. A tap opens one and chooses it at the same time. */
  function browse(at) {
    RF.get('/api/folders', { path: at }, RF.live(function (error, data) {
      var box = RF.el('div.pick');
      function row(label, icon, go) { return RF.el('button', { type: 'button', onclick: function () { browse(go); } }, [RF.icon(icon), RF.el('span', null, label)]); }
      if (error) {
        if (at) { browse(''); } else { RF.toast(error.message); }
        return;
      }
      path.value = data.path;
      if (data.parent !== null) { box.appendChild(row('Back', 'left', data.parent)); }
      data.folders.forEach(function (f) { box.appendChild(row(f.name, 'folder', f.path)); });
      if (at && !data.folders.length) { box.appendChild(RF.el('p.muted', null, 'No folders in here. Add this one below.')); }
      RF.clear(picker).appendChild(box);
    }));
  }

  function draw() {
    RF.get('/api/libraries', null, RF.live(function (error, rows) {
      RF.clear(list);
      if (error) { list.appendChild(RF.failure(error, draw)); return; }
      rows.forEach(function (l) {
        var scan = RF.el('button.btn.small', { type: 'button' }, 'Rescan');
        scan.onclick = function () {
          RF.busy(scan, 'Scanning', function (done) {
            RF.post('/api/libraries/' + l.id + '/scan', {}, function (problem, now) {
              done();
              RF.toast(problem ? problem.message : now.item_count + ' videos found');
              draw();
            });
          });
        };
        list.appendChild(RF.el('section.panel', null, RF.el('div.conn', null, [
          RF.el('div.who', null, [RF.el('b', null, l.name), RF.el('span.muted', null, l.folder_path), RF.el('span.health', null, l.item_count + (l.item_count === 1 ? ' video' : ' videos'))]),
          RF.el('div.btns', null, [scan, RF.confirmButton('Remove', 'Tap again. Files stay.', function () {
            RF.request('DELETE', '/api/libraries/' + l.id, null, function (problem) { if (problem) { RF.toast(problem.message); } else { draw(); } });
          })])
        ])));
      });
    }));
  }

  form.onsubmit = function (e) {
    e.preventDefault();
    if (!path.value) { path.focus(); return; }
    RF.busy(button, 'Scanning', function (done) {
      RF.post('/api/libraries', { folder_path: path.value, name: name.value, media_type: type }, function (error, l) {
        done();
        if (error) { RF.toast(error.message); return; }
        RF.toast(l.item_count + ' videos found in ' + l.name);
        name.value = '';
        if (local) { browse(''); } else { path.value = ''; }
        draw();
      });
    });
  };
  root.appendChild(RF.el('section.panel', null, [RF.el('h2', null, 'Add a folder'), RF.el('p', null, 'Videos are only read, never changed. Names like "Show S01E02" become series.'), form]));
  root.appendChild(list);
  if (local) {
    /* The phone app has to ask for the videos first. */
    window.rfVideos = RF.live(function (allowed) {
      browse('');
      if (!allowed) { RF.toast('Without this permission Rustflix cannot see your videos'); }
    });
    if (window.RustflixApp) { window.RustflixApp.askForVideos(); } else { browse(''); }
  }
  draw();
};

/* ---- Devices: how another screen gets here ---- */

RF.copy = function (text, said) {
  var box = RF.el('textarea', { value: text, readonly: 'readonly', style: 'position:fixed;top:0;left:-999px' }), done = false;
  document.body.appendChild(box);
  box.focus();
  box.setSelectionRange(0, text.length);
  try { done = document.execCommand('copy'); } catch (e) { /* then it can still be typed */ }
  document.body.removeChild(box);
  RF.toast(done ? said || 'Address copied' : text);
};

RF.tabs.devices = function (root) {
  var s = RF.settings, url = s.lan_url, phone = RF.machine() === 'phone', step = 0;
  function line(title, text) {
    step++;
    return RF.el('li', null, [RF.el('i', null, step), RF.el('b', null, title), RF.el('span', null, text)]);
  }
  if (!url) {
    root.appendChild(RF.el('section.panel', null, [
      RF.el('h2', null, 'No network'),
      RF.el('p', null, phone ? 'Turn on Wi-Fi or the hotspot of this phone, so that other devices can reach it.' : 'This PC is not connected to a network, so other devices cannot reach it.'),
      RF.el('button.btn.main', { type: 'button', onclick: function () { RF.render(); } }, 'Check again')
    ]));
    return;
  }
  root.appendChild(RF.el('section.panel.link', null, [
    RF.el('div.code', { 'aria-hidden': 'true' }, RF.qr(url)),
    RF.el('div.link-text', null, [
      RF.el('h2', null, 'Watch on another screen'),
      RF.el('p', null, 'Point the camera of a phone or tablet at the code, or type this address into any browser:'),
      RF.el('div.address', null, url.replace('http://', '')),
      RF.el('button.btn', { type: 'button', onclick: function () { RF.copy(url); } }, 'Copy address')
    ])
  ]));
  root.appendChild(RF.el('section.panel', null, [
    RF.el('h2', null, 'How it works'),
    RF.el('ol.steps', null, [
      line('Same network', phone ? 'The other device uses the same Wi-Fi as this phone, or the hotspot of this phone.' : 'The other device uses the same Wi-Fi or router as this PC.'),
      line('Open the address', 'Nothing has to be installed there. Even an iPad from 2012 only needs its browser.'),
      line('Keep it at hand', 'iPhone and iPad: Share, then Add to Home Screen. Android: the ⋮ menu, then Add to Home screen.')
    ]),
    RF.el('p.muted.last', null, phone ? 'Rustflix keeps running while you use other apps. A notification shows that, and stops it.' : 'Rustflix has to be running on this PC. If the address does not open elsewhere, allow Rustflix in the Windows firewall for private networks.')
  ]));
};

/* ---- Playback ---- */

RF.tabs.playback = function (root) {
  var s = RF.settings, key, ffmpeg, browser, local = s.on_this_pc;
  function send(change, text) {
    RF.post('/api/settings', change, function (error) {
      RF.toast(error ? error.message : text || 'Saved');
      if (!error) { RF.loadSettings(function () {}); }
    });
  }
  key = RF.el('input.input', { type: 'password', autocomplete: 'off', placeholder: s.tmdb_key_set ? 'A key is saved' : 'Paste your key' });
  ffmpeg = RF.el('input.input', { type: 'text', value: s.ffmpeg_path, disabled: !local, placeholder: 'Found automatically', spellcheck: 'false' });
  browser = RF.el('input.input', { type: 'text', value: s.browser_path, disabled: !local, placeholder: 'Found automatically', spellcheck: 'false' });
  if (s.ffmpeg && s.ffmpeg !== 'ready') { root.appendChild(RF.converter()); }
  root.appendChild(RF.el('section.panel', null, [
    RF.el('h2', null, 'Playback'),
    RF.el('p', null, 'Automatic plays a stream as it is when every device can, and lets the ' + RF.machine() + ' convert it otherwise.'),
    RF.el('div.half', null, [
      RF.el('div', null, RF.field('Playback mode', RF.select('Playback mode', [['auto', 'Automatic'], ['direct', 'Always start with Direct Proxy'], ['safe', 'Always use Safe Transcode']], s.playback_mode, function (v) { send({ playback_mode: v }); }))),
      RF.el('div', null, RF.field('Converted picture size', RF.select('Converted picture size', [['auto', 'Automatic'], ['720p', '720p, less work for the ' + RF.machine()], ['1080p', '1080p, sharper']], s.transcode_quality, function (v) { send({ transcode_quality: v }); })))
    ]),
    RF.checkbox('Show JavaScript errors on screen', s.debug_overlay, function (on) { send({ debug_overlay: on }); })
  ]));
  root.appendChild(RF.el('section.panel', null, [
    RF.el('h2', null, 'Artwork for local files'),
    RF.el('p', null, 'With a free TMDB API key, posters and descriptions are looked up by title.'),
    RF.field('TMDB API key', key),
    RF.el('div.btns', null, [
      RF.el('button.btn', { type: 'button', onclick: function () { if (key.value) { send({ tmdb_api_key: key.value }, 'Saved. Artwork is being looked up.'); key.value = ''; } } }, 'Save key'),
      s.tmdb_key_set ? RF.el('button.btn', { type: 'button', onclick: function () { send({ tmdb_api_key: '' }, 'Key removed'); } }, 'Remove key') : null
    ])
  ]));
  root.appendChild(RF.el('section.panel', null, [
    RF.el('h2', null, RF.machine() === 'phone' ? 'Network' : 'Programs and network'),
    local ? null : RF.el('div.note', null, 'These can only be changed in a browser on the ' + RF.machine() + ' itself.'),
    /* The phone app brings everything along. */
    RF.machine() === 'phone' ? null : RF.el('div', null, [
      RF.field('FFmpeg program', ffmpeg, 'Full path to ffmpeg. Leave empty to find it automatically.'),
      RF.field('Browser for the headless sniffer', browser, 'Full path to Chrome, Edge, Brave or Chromium.'),
      RF.el('div.btns', null, RF.el('button.btn', { type: 'button', disabled: !local, onclick: function () { send({ ffmpeg_path: ffmpeg.value, browser_path: browser.value }); } }, 'Save programs'))
    ]),
    local ? RF.checkbox('Answer devices outside the home network. There is no password, so anyone who finds the address can use Rustflix.', s.remote_access, function (on) { send({ remote_access: on }); }) : null
  ]));
};

/* FFmpeg is missing: what it is for, and how to get it. */
RF.converter = function () {
  var s = RF.settings, words = RF.el('p'), box = RF.el('div.btns');
  function say(text) { RF.clear(words).appendChild(document.createTextNode(text)); }
  function wait() {
    say('Installing FFmpeg. This takes a few minutes, and you can go on using Rustflix.');
    RF.clear(box).appendChild(RF.el('div.spin.left'));
    setTimeout(RF.live(function () {
      RF.loadSettings(RF.live(function () {
        if (RF.settings.ffmpeg === 'installing') { wait(); return; }
        RF.toast(RF.settings.ffmpeg === 'ready' ? 'FFmpeg is ready' : 'FFmpeg was not installed');
        RF.render();
      }));
    }), 2500);
  }
  function ask() {
    say((s.ffmpeg === 'failed' ? 'That did not work: ' + s.ffmpeg_problem + ' ' : '') + 'Some videos play only on newer devices. With the free program FFmpeg, Rustflix converts them while you watch. ' +
      (!s.can_install_ffmpeg ? 'Get it from ffmpeg.org and start Rustflix again.' : s.on_this_pc ? 'The download is about 100 MB.' : 'Open this page on the PC to install it with one click.'));
    RF.clear(box);
    if (s.can_install_ffmpeg && s.on_this_pc) {
      box.appendChild(RF.el('button.btn.main', { type: 'button', onclick: function () {
        RF.post('/api/ffmpeg/install', {}, function (error) { if (error) { RF.toast(error.message); } else { wait(); } });
      } }, s.ffmpeg === 'failed' ? 'Try again' : 'Install FFmpeg'));
    }
  }
  if (s.ffmpeg === 'installing') { wait(); } else { ask(); }
  return RF.el('section.panel', null, [RF.el('h2', null, 'FFmpeg is missing'), words, box]);
};

/* ---- Diagnostics ---- */

RF.tabs.diagnostics = function (root) {
  RF.get('/api/diagnostics', null, RF.live(function (error, d) {
    var table = RF.el('table.kv'), rows, video = document.createElement('video'), i;
    if (error) { root.appendChild(RF.failure(error)); return; }
    rows = [
      ['Rustflix', d.version], ['Address for other devices', d.lan_url || 'Not on a network'],
      ['FFmpeg', d.ffmpeg ? d.ffmpeg_version + ', ' + d.ffmpeg : 'Not found'], ['Converts with', d.encoder + ' at ' + d.encoder_speed + '× real time, up to ' + d.transcode_height + 'p'],
      ['Headless sniffer', d.browser || 'No Chrome, Edge or Brave found'], ['Conversions running', d.running_transcodes], ['Cache', d.cache_mb + ' MB'],
      ['This browser', d.your_browser], ['Screen', window.innerWidth + ' × ' + window.innerHeight + ', scale ' + (window.devicePixelRatio || 1)],
      ['HLS video', RF.hls.own ? 'Yes' : RF.hls.helped ? 'Yes, with hls.js' : 'No'], ['H.264 High 4.1', video.canPlayType('video/mp4; codecs="avc1.640029, mp4a.40.2"') ? 'Yes' : 'No']
    ];
    for (i = 0; i < rows.length; i++) { table.appendChild(RF.el('tr', null, [RF.el('td', null, rows[i][0]), RF.el('td', null, String(rows[i][1]))])); }
    root.appendChild(RF.el('section.panel', null, [
      RF.el('h2', null, 'Status'), table,
      RF.el('div.btns', { style: 'margin-top:14px' }, RF.el('button.btn', { type: 'button', onclick: function () {
        RF.post('/api/cache/clear', {}, function (problem) { RF.toast(problem ? problem.message : 'Cache cleared'); });
      } }, 'Clear cached pictures'))
    ]));
    root.appendChild(RF.el('section.panel', null, [
      RF.el('h2', null, 'JavaScript errors'),
      d.client_log.length ? RF.el('pre.console', null, d.client_log.join('\n')) : RF.el('p', { style: 'margin:0' }, 'None reported by any device since Rustflix started.')
    ]));
  }));
};

/* 45-others.js */
/* Settings: Others' Connections. On top the public list, which is reviewed. Then the other devices at home: every Rustflix
   keeps its connections on its own device and shows them to the others there, except those its owner has hidden. */

RF.kinds = { site: 'Website or API', stremio: 'Stremio add-on', m3u: 'M3U playlist' };

RF.tabs.others = function (root) {
  var world = RF.el('div'), devices = RF.el('div'), friend = RF.el('div'), mine = RF.el('div'), last = '', timer = null, looked = false;

  /* A connection of somebody else, with the one button that matters. */
  function offer(c, from) {
    var button = RF.el('button.btn.small' + (c.have ? '' : '.main'), { type: 'button', disabled: c.have }, c.have ? [RF.icon('check'), 'Added'] : [RF.icon('plus'), 'Add']);
    button.onclick = function () {
      if (!RF.settings.risk_accepted) { RF.toast('First accept the note under Connections'); RF.go('/settings/connections'); return; }
      RF.busy(button, 'Adding', function (done) {
        RF.post('/api/connections', { kind: c.kind, name: c.name, blueprint: c.blueprint }, function (error) {
          done();
          if (error) { RF.toast(error.message); return; }
          c.have = true;
          button.className = 'btn small';
          button.disabled = true;
          RF.clear(button).appendChild(RF.icon('check'));
          button.appendChild(document.createTextNode('Added'));
          RF.toast(c.name + ' is now in your Rustflix');
          last = '';
          own();
        });
      });
    };
    return RF.el('div.offer', null, [
      RF.mono(c.name),
      RF.el('div.who', null, [RF.el('b', null, c.name), c.about ? RF.el('span.about-it', null, c.about) : null, RF.el('span.muted', null, c.host + ' · ' + (RF.kinds[c.kind] || c.kind))]), button
    ]);
  }

  function shelf(s, from) {
    var n = s.connections.length;
    return RF.el('section.panel.peer', null, [
      RF.el('div.peer-head', null, [RF.el('i', null, RF.icon(from ? 'heart' : 'screens')), RF.el('div', null, [RF.el('h2', null, s.name), RF.el('span.muted', null, !n ? 'Shows no connections' : n === 1 ? '1 connection' : n + ' connections')])]),
      RF.el('div', null, s.connections.map(function (c) { return offer(c, from); }))
    ]);
  }

  /* The list everyone can see. Nothing gets onto it by itself: people suggest a connection on GitHub, and it is reviewed. */
  function everyone() {
    var body = RF.el('div', null, RF.el('div.spin.left'));
    RF.clear(world).appendChild(RF.el('section.panel.peer', null, [
      RF.el('div.peer-head', null, [RF.el('i', null, RF.icon('globe')), RF.el('div', null, [RF.el('h2', null, 'From everywhere'), RF.el('span.muted', null, 'Suggested by people around the world, reviewed before it appears')])]),
      body, RF.el('div.btns.more', null, RF.el('button.btn.small', { type: 'button', onclick: suggest }, [RF.icon('plus'), 'Suggest one of yours']))
    ]));
    RF.get('/api/public', null, RF.live(function (error, data) {
      RF.clear(body);
      if (error) { body.appendChild(RF.el('p.muted', null, 'The public list cannot be reached right now.')); return; }
      if (!data.connections.length) { body.appendChild(RF.el('p.muted', null, 'Nothing here yet. The first one could be yours.')); }
      data.connections.forEach(function (c) { body.appendChild(offer(c)); });
    }));
  }

  /* What is going to be public is shown before anything leaves this device; the last step happens on GitHub. */
  function suggest() {
    RF.get('/api/connections', null, RF.live(function (error, rows) {
      var about = RF.el('input.input', { type: 'text', maxlength: '200', placeholder: 'For example: free short films' }), go = RF.el('div'), ok, choice, box;
      if (error) { RF.toast(error.message); return; }
      if (!rows.length) { RF.toast('Connect something first, then you can suggest it'); return; }
      function ready() {
        RF.clear(go);
        if (!ok.box.checked || !about.value) { go.appendChild(RF.el('button.btn.main', { type: 'button', disabled: true }, 'Continue on GitHub')); return; }
        RF.get('/api/shared/code', { id: choice }, RF.live(function (problem, data) {
          var c = rows.filter(function (r) { return String(r.id) === String(choice); })[0];
          if (problem) { RF.toast(problem.message); return; }
          RF.clear(go).appendChild(RF.el('a.btn.main', { target: '_blank', rel: 'noopener', href: 'https://github.com/T4fs/rustflix/issues/new' + RF.query({
            template: 'connection.yml', title: 'Connection: ' + c.name, name: c.name, about: about.value, code: data.code
          }) }, 'Continue on GitHub'));
        }));
      }
      choice = rows[0].id;
      ok = RF.checkbox('This source has the right to show what it shows, and everyone may see that I suggested it.', false, ready);
      about.oninput = function () { clearTimeout(RF.wordTimer); RF.wordTimer = setTimeout(RF.live(ready), 300); };
      box = RF.el('section.panel', null, [
        RF.el('h2', null, 'Suggest a connection for everyone'),
        RF.el('p', null, 'Its name, address and rules become public. Cookies, keys and what you watch do not. You need a free GitHub account, and it appears once it has been reviewed.'),
        RF.field('Connection', RF.select('Connection', rows.map(function (r) { return [String(r.id), r.name]; }), String(choice), function (v) { choice = v; ready(); })),
        RF.field('What is in it?', about), ok, RF.el('div.btns.more', null, [go, RF.el('button.btn', { type: 'button', onclick: everyone }, 'Cancel')])
      ]);
      RF.clear(world).appendChild(box);
      ready();
    }));
  }

  function nobody() {
    var address = RF.el('input.input', { type: 'text', placeholder: '192.168.1.20:8080', 'aria-label': 'Address of the other Rustflix', autocorrect: 'off', autocapitalize: 'off', spellcheck: 'false' });
    var button = RF.el('button.btn', { type: 'submit' }, 'Look');
    var form = RF.el('form.inline', { onsubmit: function (e) {
      e.preventDefault();
      if (!address.value) { address.focus(); return; }
      RF.busy(button, 'Looking', function (done) {
        RF.get('/api/nearby', { address: address.value }, RF.live(function (error, data) {
          done();
          if (error) { RF.toast(error.message); return; }
          RF.clear(friend).appendChild(shelf(data.others[0]));
        }));
      });
    } }, [address, button]);
    return RF.el('section.panel.lonely', null, [
      RF.el('div.radar', { 'aria-hidden': 'true' }, [RF.el('i'), RF.el('i'), RF.el('span', null, RF.icon('screens'))]),
      RF.el('h2', null, looked ? 'No other Rustflix yet' : 'Looking around'),
      RF.el('p', null, 'As soon as another PC or phone in this network runs Rustflix, it appears here with everything its owner shows.'),
      RF.el('details', null, [RF.el('summary', null, 'It is running, but does not appear'), RF.el('p.muted', null, 'Some routers keep devices from finding each other. Then enter the address the other Rustflix shows under Devices.'), form])
    ]);
  }

  function look() {
    clearTimeout(timer);
    RF.get('/api/nearby', null, RF.live(function (error, data) {
      var now = JSON.stringify([error, data && data.others]);
      /* Drawn anew only when something changed: an open field must keep what was typed. */
      if (now !== last) {
        last = now;
        RF.clear(devices);
        if (error) { devices.appendChild(RF.failure(error, look)); return; }
        looked = true;
        if (data.others.length) { data.others.forEach(function (s) { devices.appendChild(shelf(s)); }); } else { devices.appendChild(nobody()); }
      }
      timer = setTimeout(RF.live(look), 6000);
    }));
  }

  /* What this device shows, and the same as a text for friends elsewhere. */
  function own() {
    RF.get('/api/connections', null, RF.live(function (error, rows) {
      var name = RF.el('input.input', { type: 'text', maxlength: '40', value: RF.settings.device_name }), list = RF.el('div'), copy, all;
      function shared() { return rows.filter(function (c) { return c.shared; }).length; }
      function label() {
        copy.disabled = !shared();
        RF.clear(copy).appendChild(RF.icon('copy'));
        copy.appendChild(document.createTextNode('Copy code for a friend'));
        all.style.display = shared() < rows.length ? '' : 'none';
      }
      /* Connections from before version 1.2 are still hidden. */
      function showAll() {
        var left = rows.filter(function (c) { return !c.shared; });
        function next() {
          var c = left.shift();
          if (!c) { own(); return; }
          RF.request('PUT', '/api/connections/' + c.id, { shared: true }, function (problem) { if (problem) { RF.toast(problem.message); } next(); });
        }
        next();
      }
      if (error) { RF.clear(mine).appendChild(RF.failure(error, own)); return; }
      copy = RF.el('button.btn', { type: 'button', onclick: function () {
        RF.get('/api/shared/code', null, function (problem, data) {
          if (problem) { RF.toast(problem.message); return; }
          RF.copy(data.code, 'Code copied. Send it to a friend.');
        });
      } });
      all = RF.el('button.btn', { type: 'button', onclick: showAll }, 'Show all');
      name.onchange = function () {
        RF.post('/api/settings', { device_name: name.value }, function (problem) {
          RF.toast(problem ? problem.message : 'Others now see this device as ' + (name.value || 'its usual name'));
          RF.loadSettings(function () {});
        });
      };
      rows.forEach(function (c) {
        var line = RF.checkbox(' ', c.shared, function (on) {
          RF.request('PUT', '/api/connections/' + c.id, { shared: on }, function (problem) {
            if (problem) { RF.toast(problem.message); line.box.checked = !on; return; }
            c.shared = on;
            label();
            RF.toast(on ? 'Others at home can see ' + c.name : c.name + ' is hidden');
          });
        });
        line.className += ' switch';
        line.box.setAttribute('aria-label', 'Show ' + c.name + ' to others');
        list.appendChild(RF.el('div.offer', null, [RF.mono(c.name), RF.el('div.who', null, [RF.el('b', null, c.name), RF.el('span.muted', null, c.base_url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/.*$/, ''))]), line]));
      });
      label();
      RF.clear(mine).appendChild(RF.el('section.panel', null, [
        RF.el('h2', null, 'What others at home see'),
        RF.el('p', null, rows.length ? 'Other people in your home network see these connections. Switch off what you want to keep to yourself. Cookies, keys and what you watch always stay on this device.' : 'Your connections will be visible to others in your home network, and you can hide each of them here.'),
        list, rows.length ? RF.el('div.half.top', null, [RF.el('div', null, RF.field('Name of this device', name))]) : null,
        rows.length ? RF.el('div.btns', null, [copy, all]) : null
      ]));
    }));
  }

  function fromFriend() {
    var text = RF.el('textarea.input.code-in', { placeholder: 'RUSTFLIX1.…', 'aria-label': 'Code from a friend', spellcheck: 'false', autocapitalize: 'off', autocorrect: 'off' });
    var button = RF.el('button.btn', { type: 'submit' }, 'Look inside');
    return RF.el('section.panel', null, [
      RF.el('h2', null, 'A code from a friend'),
      RF.el('p', null, 'Friends in another home can copy their connections as a text and send it with any messenger. Paste it here to see what is in it.'),
      RF.el('form', { onsubmit: function (e) {
        e.preventDefault();
        if (!text.value) { text.focus(); return; }
        if (!RF.settings.risk_accepted) { RF.toast('First accept the note under Connections'); RF.go('/settings/connections'); return; }
        RF.busy(button, 'Reading', function (done) {
          RF.post('/api/shared/code', { code: text.value }, RF.live(function (error, data) {
            done();
            if (error) { RF.toast(error.message); return; }
            text.value = '';
            RF.clear(friend).appendChild(shelf(data, true));
          }));
        });
      } }, [text, button])
    ]);
  }

  root.appendChild(RF.el('p.lead', null, 'Add what others use with one click: from the public list, from the devices in your home, or from a friend.'));
  root.appendChild(world);
  root.appendChild(devices);
  root.appendChild(friend);
  root.appendChild(mine);
  root.appendChild(fromFriend());
  RF.leave = function () { clearTimeout(timer); };
  devices.appendChild(nobody());
  everyone();
  look();
  own();
};

/* 50-start.js */
/* Getting started: a new Rustflix asks what you are into and connects what fits from the public list. With one choice the
   sources are picked for you, with both you pick them yourself. */

RF.tastes = [['anime', 'Anime', 'ninja'], ['movie', 'Movies', 'popcorn']];

/* Shown by itself until somebody has been through it or said no. */
RF.isNew = function () { return RF.store.get('rf-started') !== '1'; };

RF.pages.start = function (root) {
  /* More than this at once would only be confusing. */
  var MOST = 6, stage = RF.el('div.door.begin'), likes = {}, agreed = !!(RF.settings && RF.settings.risk_accepted), known = null;
  root.appendChild(stage);

  function leave(path) { RF.store.set('rf-started', '1'); RF.go(path || '/', true); }
  function later(text) { return RF.el('button.later', { type: 'button', onclick: function () { leave(); } }, text); }
  function chosen() { return RF.tastes.filter(function (t) { return likes[t[0]]; }); }
  function kinds(c) { return (c.blueprint && c.blueprint.media_types) || []; }
  function fits(c, type) { return kinds(c).indexOf(type) >= 0; }
  function head(title, text) {
    RF.clear(stage);
    window.scrollTo(0, 0);
    stage.appendChild(RF.el('i.star'));
    stage.appendChild(RF.el('h1', null, title));
    if (text) { stage.appendChild(RF.el('p.lead', null, text)); }
  }

  /* 1. What are you into? */
  function ask() {
    var row = RF.el('div.people'), next, ok = null;
    function ready() { next.disabled = !chosen().length || !agreed; }
    head('What are you into?', 'Welcome to Rustflix! Pick one or both, and it connects sources that fit.');
    RF.tastes.forEach(function (t, i) {
      var tile = RF.el('button.person', { type: 'button', style: '-webkit-animation-delay:' + i * 70 + 'ms;animation-delay:' + i * 70 + 'ms' }, [
        RF.el('span.pic', null, [RF.face(t[2]), RF.el('i.tick', null, RF.icon('check'))]), RF.el('b', null, t[1])
      ]);
      function draw() {
        tile.className = likes[t[0]] ? 'person on' : 'person';
        tile.setAttribute('aria-pressed', likes[t[0]] ? 'true' : 'false');
      }
      tile.onclick = function () { likes[t[0]] = !likes[t[0]]; draw(); ready(); };
      draw();
      row.appendChild(tile);
    });
    next = RF.el('button.btn.main.big', { type: 'button', onclick: function () {
      RF.busy(next, 'One moment', function (done) {
        if (RF.settings && RF.settings.risk_accepted) { look(done); return; }
        RF.post('/api/connections/accept-risk', {}, RF.live(function (error, data) {
          if (error) { done(); RF.toast(error.message); return; }
          RF.settings.risk_accepted = data.risk_accepted;
          look(done);
        }));
      });
    } }, 'Continue');
    stage.appendChild(row);
    if (!(RF.settings && RF.settings.risk_accepted)) {
      ok = RF.checkbox('I understand and add external sources at my own risk.', agreed, function (on) { agreed = on; ready(); });
      stage.appendChild(ok);
    }
    stage.appendChild(RF.el('div.onward', null, next));
    stage.appendChild(later('Skip, I will set it up myself'));
    ready();
  }

  function look(done) {
    if (known) { sort(); return; }
    RF.get('/api/public', null, RF.live(function (error, data) {
      done();
      if (error) { none('The list of sources cannot be reached', 'Check the internet connection of this ' + RF.machine() + ' and try again.'); return; }
      known = data.connections;
      sort();
    }));
  }

  /* One choice: picked for you. Both: you pick. */
  function sort() {
    var mine = chosen(), list;
    if (mine.length > 1) {
      if (!known.some(function (c) { return mine.some(function (t) { return fits(c, t[0]); }); })) { none(); } else { pick(mine); }
      return;
    }
    list = known.filter(function (c) { return fits(c, mine[0][0]); }).slice(0, MOST);
    if (list.length) { connect(list, 'Picked for you'); } else { none(); }
  }

  function none(title, text) {
    head(title || 'Nothing fits yet', text || 'The public list has no source for this yet. You can connect your own in the settings.');
    stage.appendChild(RF.el('div.onward', null, [
      RF.el('button.btn.main', { type: 'button', onclick: function () { leave('/settings/connections'); } }, 'Connect my own'),
      RF.el('button.btn', { type: 'button', onclick: ask }, 'Back')
    ]));
    stage.appendChild(later('Not now'));
  }

  /* 2. Only after both were chosen: which of them? */
  function pick(mine) {
    var box = RF.el('section.panel'), marked = [], go;
    function label() {
      go.disabled = !marked.length;
      go.textContent = !marked.length ? 'Pick at least one' : marked.length === 1 ? 'Add 1 source' : 'Add ' + marked.length + ' sources';
    }
    head('Pick your sources', 'They come from the public list. You can change this at any time.');
    mine.forEach(function (t) {
      /* What has both is listed once, with the first. */
      var list = known.filter(function (c) { return fits(c, t[0]) && !mine.some(function (o) { return o !== t && mine.indexOf(o) < mine.indexOf(t) && fits(c, o[0]); }); });
      if (!list.length) { return; }
      box.appendChild(RF.el('h2', null, t[1]));
      list.forEach(function (c, i) {
        var line = RF.checkbox(' ', i < MOST, function (on) {
          if (on) { marked.push(c); } else { marked.splice(marked.indexOf(c), 1); }
          label();
        });
        if (i < MOST) { marked.push(c); }
        line.className += ' switch';
        line.box.setAttribute('aria-label', c.name);
        box.appendChild(row(c, line));
      });
    });
    go = RF.el('button.btn.main.big', { type: 'button', onclick: function () { connect(marked, 'Getting them ready'); } });
    label();
    stage.appendChild(box);
    stage.appendChild(RF.el('div.onward', null, go));
    stage.appendChild(RF.el('button.later', { type: 'button', onclick: ask }, 'Back'));
  }

  function row(c, end) {
    return RF.el('div.offer', null, [RF.mono(c.name), RF.el('div.who', null, [RF.el('b', null, c.name), RF.el('span.about-it', null, c.about || c.host)]), end]);
  }

  /* 3. One after the other, so that each shows how it went. */
  function connect(list, title) {
    var box = RF.el('section.panel'), end = RF.el('div'), good = 0, at = 0;
    var states = list.map(function (c) {
      var state = RF.el('span.state', null, RF.el('i.spin.tiny'));
      box.appendChild(row(c, state));
      return state;
    });
    function mark(i, error) {
      RF.clear(states[i]).appendChild(error ? document.createTextNode('Not now') : RF.icon('check'));
      states[i].className = error ? 'state bad' : 'state ok';
      states[i].setAttribute('role', 'img');
      states[i].setAttribute('aria-label', error ? 'Did not work: ' + error.message : 'Connected');
      if (error) { RF.toast(error.message); } else { good++; }
    }
    function next() {
      var c = list[at];
      if (!c) { finish(); return; }
      function done(error) { mark(at, error); if (!error) { c.have = true; } at++; next(); }
      if (c.have) { done(null); return; }
      RF.post('/api/connections', { kind: c.kind, name: c.name, blueprint: c.blueprint }, RF.live(done));
    }
    function finish() {
      if (!good) {
        stage.childNodes[1].textContent = 'That did not work';
        end.appendChild(RF.el('div.onward', null, RF.el('button.btn.main', { type: 'button', onclick: function () { connect(list, title); } }, 'Try again')));
        end.appendChild(later('Not now'));
        return;
      }
      RF.store.set('rf-started', '1');
      stage.childNodes[1].textContent = 'You’re all set';
      end.appendChild(RF.el('div.onward', null, [
        RF.el('button.btn.main.big', { type: 'button', onclick: function () { leave('/'); } }, [RF.icon('play'), 'Start watching']),
        RF.el('button.btn.big', { type: 'button', onclick: function () { leave('/settings/devices'); } }, [RF.icon('screens'), 'Watch on another screen'])
      ]));
      end.appendChild(RF.el('p.muted', null, 'More sources and your own videos are waiting under Settings.'));
    }
    head(title, chosen().length > 1 ? '' : 'From the public list, for ' + chosen()[0][1].toLowerCase() + '.');
    stage.appendChild(box);
    stage.appendChild(end);
    next();
  }

  ask();
};

/* 90-start.js */
/* Startup. */
window.onpopstate = function () { RF.render(); };

/* Focus rings only for keyboard users; on touch they would stick to tapped buttons. */
document.addEventListener('keydown', function (e) {
  if (e.keyCode === 9) { document.documentElement.className = 'keys'; }
  if (e.keyCode === 191 && !/INPUT|TEXTAREA|SELECT/.test(document.activeElement.tagName)) {
    e.preventDefault();
    RF.searchBox.focus();
  }
}, false);
document.addEventListener('touchstart', function () { document.documentElement.className = ''; }, false);

RF.loadSettings(function () { RF.loadPeople(function () { RF.render(); }); });

}());
