/* The landing page of Rustflix: the star behind the glass, the pictures, and the film that changes screens.
   Plain ES5 without libraries, so the iPad 4 can run it too. */
(function () {
  'use strict';

  var calm = !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  function id(name) { return document.getElementById(name); }
  function each(list, fn) { for (var i = 0; i < list.length; i++) { fn(list[i], i); } }
  function seen(node) { var r = node.getBoundingClientRect(); return r.bottom > 0 && r.top < window.innerHeight; }

  /* ---- fine grain, so dark gradients show no steps ---- */

  (function () {
    var c = document.createElement('canvas'), x = c.getContext('2d'), d, i, url;
    c.width = c.height = 120;
    d = x.createImageData(120, 120);
    for (i = 0; i < d.data.length; i += 4) {
      d.data[i] = d.data[i + 1] = d.data[i + 2] = Math.random() * 255;
      d.data[i + 3] = 20;
    }
    x.putImageData(d, 0, 0);
    url = 'url(' + c.toDataURL() + ')';
    each(document.querySelectorAll('.grain'), function (g) { g.style.backgroundImage = url; });
  }());

  /* ---- the star behind ribbed glass ----
     The view behind the glass is drawn first, already squeezed sideways. Each rib then copies its own part of it, wider
     than the rib itself, as real ribbed glass does. Copying needs no scaling, so it is cheap even without a graphics card. */

  /* Colours of the three pictures: [x, y, radius, colour], as shares of the glass. */
  var LIGHT = [
    { a: '116, 156, 206', spots: [[0.8, 0.34, 0.5, '78, 142, 168'], [1.04, 0.6, 0.46, '26, 78, 178'], [0.56, 0.66, 0.4, '176, 78, 74'], [0.6, 0.06, 0.4, '112, 92, 158']] },
    { a: '216, 50, 50', spots: [[0.86, 0.3, 0.56, '186, 30, 34'], [0.55, 0.62, 0.42, '196, 142, 62'], [1.02, 0.7, 0.4, '150, 24, 40'], [0.52, 0.04, 0.34, '92, 40, 52']] },
    { a: '92, 138, 255', spots: [[0.84, 0.32, 0.54, '58, 108, 236'], [0.56, 0.64, 0.42, '40, 154, 160'], [1.04, 0.66, 0.42, '40, 60, 190'], [0.56, 0.05, 0.36, '64, 62, 150']] }
  ];
  var ZOOM = 2.3, SCALE = 0.5, STAR = 256;
  var glass = id('glass'), canvas = id('light'), ctx = canvas.getContext('2d'), view = document.createElement('canvas'), vx = view.getContext('2d');
  var star = new Image(), glow = null, rooms = [], ribs = 14, W = 0, H = 0, edge = 0, is = 0, was = 0, since = -9999, last = 0, spent = 0, drawn = 0, from = 0, tired = 0;

  function sheet(w, h) {
    var c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    return c;
  }

  /* From here on, x is squeezed: a place on the glass divided by ZOOM. */
  function room(light) {
    var c = sheet(view.width, H), x = c.getContext('2d');
    x.fillStyle = '#08080a';
    x.fillRect(0, 0, c.width, H);
    x.globalCompositeOperation = 'lighter';
    x.scale(1 / ZOOM, 1);
    each(light.spots, function (s) {
      var cx = edge + s[0] * W, cy = s[1] * H, r = s[2] * Math.max(W, H * 0.9), g = x.createRadialGradient(cx, cy, 0, cx, cy, r);
      g.addColorStop(0, 'rgba(' + s[3] + ', .6)');
      g.addColorStop(0.45, 'rgba(' + s[3] + ', .22)');
      g.addColorStop(1, 'rgba(' + s[3] + ', 0)');
      x.fillStyle = g;
      x.fillRect(0, 0, c.width * ZOOM, H);
    });
    return c;
  }

  function size() {
    var w = glass.clientWidth, h = glass.clientHeight, rib;
    ribs = w > 860 ? 14 : 8;
    /* Whole pixels per rib, so that neighbours fit without a seam. */
    rib = Math.round(w * SCALE / ribs);
    W = canvas.width = rib * ribs;
    H = canvas.height = Math.round(h * SCALE);
    edge = rib * (ZOOM - 1) / 2;
    view.width = Math.ceil((W + 2 * edge) / ZOOM) + 1;
    view.height = H;
    rooms = [];
    each(LIGHT, function (l) { rooms.push(room(l)); });
  }

  /* The star as light instead of paper: its shape in several blurs, laid on top of each other. Shrinking and enlarging
     does the blurring, because older Safari cannot do it on a canvas. Bright in the middle, fading towards the tips. */
  function soften() {
    var c = sheet(STAR, STAR), x = c.getContext('2d'), fade = x.createRadialGradient(STAR / 2, STAR / 2, STAR * 0.08, STAR / 2, STAR / 2, STAR * 0.42);
    x.globalCompositeOperation = 'lighter';
    x.imageSmoothingQuality = 'high';
    each([[20, 0.42], [44, 0.34], [110, 0.42], [STAR, 0.5]], function (step) {
      var n = step[0], small = sheet(n, n);
      small.getContext('2d').drawImage(star, n * 0.1, n * 0.1, n * 0.8, n * 0.8);
      x.globalAlpha = step[1];
      x.drawImage(small, 0, 0, STAR, STAR);
    });
    x.globalAlpha = 1;
    x.globalCompositeOperation = 'destination-in';
    fade.addColorStop(0, '#000');
    fade.addColorStop(1, 'rgba(0, 0, 0, .3)');
    x.fillStyle = fade;
    x.fillRect(0, 0, STAR, STAR);
    glow = c;
  }

  function draw(now) {
    /* A frame may carry a time from just before the change, hence the lower limit. */
    var mix = Math.max(0, Math.min(1, (now - since) / 1400)), t = calm ? 0 : (tired || now) / 1000, small = W < 301, rib = W / ribs, i, g;
    var x = edge + W * (small ? 0.5 : 0.69) + Math.sin(t * 0.21) * W * (small ? 0.05 : 0.03), y = (small ? 184 : 236) * SCALE + Math.cos(t * 0.17) * 9 * SCALE, r = (small ? 176 : 285) * SCALE;
    vx.setTransform(1, 0, 0, 1, 0, 0);
    vx.globalCompositeOperation = 'source-over';
    vx.globalAlpha = 1;
    vx.drawImage(rooms[mix < 1 ? was : is], 0, 0);
    if (mix < 1) {
      vx.globalAlpha = mix * mix * (3 - 2 * mix);
      vx.drawImage(rooms[is], 0, 0);
    }
    vx.globalCompositeOperation = 'lighter';
    vx.globalAlpha = 0.85 + Math.sin(t * 0.9) * 0.07;
    vx.setTransform(1 / ZOOM, 0, 0, 1, x / ZOOM, y);
    g = vx.createRadialGradient(0, 0, 0, 0, 0, r * 1.25);
    g.addColorStop(0, 'rgba(' + LIGHT[is].a + ', .62)');
    g.addColorStop(0.3, 'rgba(' + LIGHT[is].a + ', .26)');
    g.addColorStop(1, 'rgba(' + LIGHT[is].a + ', 0)');
    vx.fillStyle = g;
    vx.fillRect(-r * 1.25, -r * 1.25, r * 2.5, r * 2.5);
    if (glow) {
      vx.rotate(Math.sin(t * 0.13) * 0.09);
      vx.drawImage(glow, -r * 1.25, -r * 1.25, r * 2.5, r * 2.5);
    }
    /* A rib in the middle of the glass at i + .5 ribs shows ZOOM ribs of the view, which are exactly one rib wide here. */
    for (i = 0; i < ribs; i++) {
      ctx.drawImage(view, Math.max(0, Math.round((edge + (i + 0.5) * rib) / ZOOM - rib / 2)), 0, rib, H, i * rib, 0, rib, H);
    }
  }

  function loop(now) {
    var began;
    window.requestAnimationFrame(loop);
    /* 24 pictures a second are plenty for something this slow. */
    if (now - last < 40 || document.hidden || window.pageYOffset > glass.clientHeight) { return; }
    /* A slow device rests between two changes of the light. */
    if (tired && now - since > 1500) { return; }
    last = now;
    began = window.performance.now();
    draw(now);
    if (!drawn) { from = now; }
    spent += window.performance.now() - began;
    drawn++;
    /* 40 pictures should take under two seconds. If they need twice that, this device has better things to do. */
    if (drawn === 40) {
      if (!tired && (spent / drawn > 14 || now - from > 4000)) { tired = now; }
      spent = drawn = 0;
    }
  }

  star.onload = function () { soften(); draw(window.performance.now()); };
  star.src = 'star.svg';

  /* ---- three pictures ---- */

  var steps = id('steps'), tell = id('tell'), shots = id('shots').querySelectorAll('img'), slides = tell.querySelectorAll('.slide');
  var dots = steps.querySelectorAll('button:not(.pause)'), pause = id('pause'), held = calm;

  function bring(n) {
    var img = shots[n];
    if (img.getAttribute('data-src')) {
      img.srcset = img.getAttribute('data-srcset');
      img.src = img.getAttribute('data-src');
      img.removeAttribute('data-src');
    }
  }

  function show(n) {
    bring(n);
    each(shots, function (s, i) { s.className = i === n ? 'on' : ''; });
    each(slides, function (s, i) { s.className = i === n ? 'slide on' : 'slide'; });
    each(dots, function (d, i) { d.className = i === n ? 'on' : ''; d.setAttribute('aria-current', i === n ? 'true' : 'false'); });
    document.documentElement.style.setProperty('--a', LIGHT[n].a);
    was = is;
    is = n;
    since = calm ? -9999 : window.performance.now();
    if (calm) { draw(since); }
  }

  function hold(on) {
    held = on;
    steps.className = on ? 'steps still' : 'steps';
    pause.setAttribute('aria-label', on ? 'Go through the pictures' : 'Pause the pictures');
    pause.querySelector('path').setAttribute('d', on ? 'M7 4.500l13 7.500-13 7.500z' : 'M7 5h3.500v14H7zM13.500 5H17v14h-3.500z');
  }

  function next() {
    var n = (is + 1) % shots.length;
    if (held) { return; }
    /* Wait for a slow connection instead of showing an empty screen. */
    if (shots[n].getAttribute('data-src') || !shots[n].complete) { bring(n); setTimeout(next, 300); return; }
    show(n);
  }

  each(dots, function (d, i) {
    d.onclick = function () { hold(true); show(i); };
    each(['animationend', 'webkitAnimationEnd'], function (name) {
      d.addEventListener(name, function () { if (d.className === 'on' && !d.done) { d.done = true; setTimeout(function () { d.done = false; }, 60); next(); } }, false);
    });
  });
  pause.onclick = function () { hold(!held); };

  /* The texts lie on top of each other; the tallest one decides the height. */
  function measure() {
    var tallest = 0;
    each(slides, function (s) { tallest = Math.max(tallest, s.offsetHeight); });
    tell.style.minHeight = tallest + 104 + 'px';
  }

  /* ---- one film, many screens ---- */

  var scene = id('scene'), devices = scene.querySelectorAll('.dev'), film = id('film'), bar = id('time'), lamp = id('shine'), current = 0, clock = 28, LENGTH = 90;

  function shine() {
    var d = devices[current], move = 'translate(' + (d.offsetLeft + d.offsetWidth / 2) + 'px, ' + (d.offsetTop + d.offsetHeight / 2 - scene.clientHeight + 210) + 'px)';
    lamp.style.webkitTransform = move;
    lamp.style.transform = move;
  }

  function goOn(n) {
    if (n === current) { return; }
    current = n;
    each(devices, function (d, i) {
      d.className = d.className.replace(' on', '') + (i === n ? ' on' : '');
      d.setAttribute('aria-pressed', i === n ? 'true' : 'false');
    });
    /* Moving it would start its layers from the beginning, so they are told how long they have been running. */
    each(film.querySelectorAll('svg'), function (layer) { layer.style.webkitAnimationDelay = layer.style.animationDelay = -clock + 's'; });
    devices[n].querySelector('.glassy').appendChild(film);
    shine();
  }

  each(devices, function (d, i) { d.onclick = function () { goOn(i); }; });
  setInterval(function () {
    var on = !calm && !document.hidden && seen(scene);
    film.className = on ? 'film' : 'film wait';
    if (on) { clock += 0.25; bar.style.width = clock % LENGTH / LENGTH * 100 + '%'; }
  }, 250);

  /* ---- small stars around the big one ---- */

  each([[7, 12, 20], [15, 30, 11], [24, 9, 13], [33, 24, 9], [41, 7, 10], [60, 10, 12], [68, 27, 10], [77, 8, 17], [86, 26, 12], [94, 12, 14], [5, 42, 9], [95, 41, 10]], function (s, i) {
    var node = document.createElement('i');
    node.className = 'spark';
    node.style.cssText = 'left:' + s[0] + '%;top:' + s[1] + '%;width:' + s[2] + 'px;height:' + s[2] + 'px;-webkit-animation-delay:-' + i * 1.3 + 's;animation-delay:-' + i * 1.3 + 's';
    id('ready').insertBefore(node, id('ready').firstChild);
  });

  /* ---- copy the command ---- */

  id('copy').onclick = function () {
    var button = this, note = button.querySelector('em'), text = button.getAttribute('data-text');
    function say(ok) {
      note.textContent = ok ? 'Copied' : 'Press Ctrl+C to copy';
      setTimeout(function () { note.textContent = 'Copy'; }, 2400);
    }
    function byHand() {
      var range = document.createRange(), selection = window.getSelection(), ok = false;
      range.selectNodeContents(button.querySelector('code'));
      selection.removeAllRanges();
      selection.addRange(range);
      try { ok = document.execCommand('copy'); } catch (e) { /* the text is selected at least */ }
      say(ok);
    }
    if (navigator.clipboard && navigator.clipboard.writeText) { navigator.clipboard.writeText(text).then(function () { say(true); }, byHand); } else { byHand(); }
  };

  /* ---- start ---- */

  function scrolled() { id('top').className = window.pageYOffset > 24 ? 'top down' : 'top'; }
  var wide = 0;
  function resized() {
    /* Phones report a new height whenever their address bar hides; only a new width matters. */
    if (window.innerWidth === wide) { return; }
    wide = window.innerWidth;
    size();
    measure();
    shine();
    draw(window.performance.now());
  }
  window.addEventListener('scroll', scrolled, false);
  window.addEventListener('resize', resized, false);
  window.addEventListener('load', function () { bring(1); bring(2); wide = 0; resized(); }, false);
  steps.hidden = false;
  tell.className = 'tell live';
  hold(calm);
  show(0);
  resized();
  scrolled();
  if (!calm) { window.requestAnimationFrame(loop); }
}());
