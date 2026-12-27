/* The landing page of Rustflix: the light behind the glass, the pictures, the film that changes screens, the update log
   and the bar. Plain ES5 without libraries, so the iPad 4 can run it too. */
(function () {
  'use strict';

  var calm = !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  /* On phones and tablets the light moves only while it changes its colour, and the bar does not follow what scrolls
     behind it. That keeps the scrolling smooth and saves the battery. */
  var touch = !(window.matchMedia && window.matchMedia('(hover: hover)').matches);
  function id(name) { return document.getElementById(name); }
  function all(query) { return document.querySelectorAll(query); }
  function each(list, fn) { for (var i = 0; i < list.length; i++) { fn(list[i], i); } }
  /* The bar is redrawn only when something moves behind it. */
  function stir(ms, fresh) { if (window.Glass) { window.Glass.wake(ms, fresh); } }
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

  /* ---- the light behind ribbed glass ----
     The view behind the glass is drawn first, already squeezed sideways. Each rib then copies its own part of it, wider
     than the rib itself, as real ribbed glass does. Copying needs no scaling, so it is cheap even without a graphics card. */

  /* Colours of the three pictures: [x, y, radius, colour], as shares of the glass. */
  var LIGHT = [
    { a: '116, 156, 206', spots: [[0.8, 0.34, 0.5, '78, 142, 168'], [1.04, 0.6, 0.46, '26, 78, 178'], [0.56, 0.66, 0.4, '176, 78, 74'], [0.6, 0.06, 0.4, '112, 92, 158']] },
    { a: '216, 50, 50', spots: [[0.86, 0.3, 0.56, '186, 30, 34'], [0.55, 0.62, 0.42, '196, 142, 62'], [1.02, 0.7, 0.4, '150, 24, 40'], [0.52, 0.04, 0.34, '92, 40, 52']] },
    { a: '255, 138, 122', spots: [[0.84, 0.32, 0.54, '214, 84, 78'], [0.56, 0.64, 0.42, '61, 107, 240'], [1.04, 0.68, 0.42, '150, 28, 62'], [0.55, 0.05, 0.36, '84, 98, 132']] },
    { a: '176, 132, 246', spots: [[0.84, 0.32, 0.54, '120, 76, 196'], [0.56, 0.66, 0.42, '182, 88, 58'], [1.04, 0.64, 0.42, '30, 120, 130'], [0.56, 0.05, 0.36, '58, 82, 168']] },
    { a: '92, 138, 255', spots: [[0.84, 0.32, 0.54, '58, 108, 236'], [0.56, 0.64, 0.42, '40, 154, 160'], [1.04, 0.66, 0.42, '40, 60, 190'], [0.56, 0.05, 0.36, '64, 62, 150']] }
  ];
  var ZOOM = 2.3, SCALE = 0.5;
  var glass = id('glass'), canvas = id('light'), SOFT = { willReadFrequently: true }, ctx = canvas.getContext('2d', SOFT), view = document.createElement('canvas'), vx = view.getContext('2d', SOFT);
  var star = new Image(), lamp = { x: 0, y: 0, r: 0 }, rooms = [], ribs = 14, W = 0, H = 0, edge = 0, is = 0, was = 0, since = -9999, last = 0, spent = 0, drawn = 0, from = 0, tired = touch ? 1 : 0;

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
    var w = glass.clientWidth, h = glass.clientHeight, logo = id('lamp'), rib;
    ribs = w > 860 ? 14 : 8;
    /* Whole pixels per rib, so that neighbours fit without a seam. */
    rib = Math.round(w * SCALE / ribs);
    W = canvas.width = rib * ribs;
    H = canvas.height = Math.round(h * SCALE);
    edge = rib * (ZOOM - 1) / 2;
    /* The star itself is a picture in front of the glass. Its glow lies right behind it. */
    lamp = { x: (logo.offsetLeft + logo.offsetWidth / 2) * W / w, y: (logo.offsetTop + logo.offsetHeight / 2) * SCALE, r: logo.offsetWidth * 0.78 * SCALE };
    view.width = Math.ceil((W + 2 * edge) / ZOOM) + 1;
    view.height = H;
    rooms = [];
    each(LIGHT, function (l) { rooms.push(room(l)); });
  }

  /* The glow of the star in one colour. */
  function shed(color, strength) {
    var r = lamp.r * 1.9, g = vx.createRadialGradient(0, 0, 0, 0, 0, r);
    g.addColorStop(0, 'rgba(255, 255, 255, .5)');
    g.addColorStop(0.16, 'rgba(' + color + ', .72)');
    g.addColorStop(0.5, 'rgba(' + color + ', .26)');
    g.addColorStop(1, 'rgba(' + color + ', 0)');
    vx.globalAlpha = Math.max(0, Math.min(1, strength));
    vx.fillStyle = g;
    vx.fillRect(-r, -r, 2 * r, 2 * r);
  }

  function draw(now) {
    /* A frame may carry a time from just before the change, hence the lower limit. */
    var mix = Math.max(0, Math.min(1, (now - since) / 1400)), t = calm ? 0 : (tired || now) / 1000, rib = W / ribs, i;
    vx.setTransform(1, 0, 0, 1, 0, 0);
    vx.globalCompositeOperation = 'source-over';
    vx.globalAlpha = 1;
    vx.drawImage(rooms[mix < 1 ? was : is], 0, 0);
    mix = mix * mix * (3 - 2 * mix);
    if (mix < 1) {
      vx.globalAlpha = mix;
      vx.drawImage(rooms[is], 0, 0);
    }
    /* The glow breathes a little and fades from one colour to the next along with the room. */
    vx.globalCompositeOperation = 'lighter';
    vx.setTransform(1 / ZOOM, 0, 0, 1, (edge + lamp.x) / ZOOM, lamp.y);
    if (mix < 1) { shed(LIGHT[was].a, (1 - mix) * (0.88 + Math.sin(t * 0.8) * 0.12)); }
    shed(LIGHT[is].a, mix * (0.88 + Math.sin(t * 0.8) * 0.12));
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
    if (window.pageYOffset < 760) { stir(30); }
    if (!drawn) { from = now; }
    spent += window.performance.now() - began;
    drawn++;
    /* 40 pictures should take under two seconds. If they need twice that, this device has better things to do. */
    if (drawn === 40) {
      if (!tired && (spent / drawn > 14 || now - from > 4000)) { tired = now; }
      spent = drawn = 0;
    }
  }

  star.onload = function () { stir(100, true); };
  star.src = 'star.svg';

  /* ---- three pictures ---- */

  var tell = id('tell'), shots = id('shots').querySelectorAll('img'), topics = tell.querySelectorAll('.topic'), pause = id('pause'), held = calm;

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
    each(topics, function (t, i) {
      t.className = i === n ? 'topic on' : 'topic';
      t.querySelector('button').setAttribute('aria-expanded', i === n ? 'true' : 'false');
    });
    document.documentElement.style.setProperty('--a', LIGHT[n].a);
    was = is;
    is = n;
    since = calm ? -9999 : window.performance.now();
    if (calm) { draw(since); }
    stir(1600);
  }

  function hold(on) {
    held = on;
    tell.className = on ? 'tell live still' : 'tell live';
    pause.setAttribute('aria-label', on ? 'Go through the pictures' : 'Pause the pictures');
    pause.querySelector('path').setAttribute('d', on ? 'M7 4.5l13 7.5-13 7.5z' : 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z');
  }

  function next() {
    var n = (is + 1) % shots.length;
    if (held) { return; }
    /* Wait for a slow connection instead of showing an empty screen. */
    if (shots[n].getAttribute('data-src') || !shots[n].complete) { bring(n); setTimeout(next, 300); return; }
    show(n);
  }

  each(topics, function (t, i) {
    var turned = 0;
    t.querySelector('button').onclick = function () { hold(true); show(i); };
    /* The line below the text has filled up: on to the next picture. Old Safari reports it under its own name as well. */
    each(['animationend', 'webkitAnimationEnd'], function (name) {
      t.addEventListener(name, function () {
        var now = window.performance.now();
        if (t.className === 'topic on' && now - turned > 900) { turned = now; next(); }
      }, false);
    });
  });
  pause.onclick = function () { hold(!held); };

  /* Room for the longest text, so that nothing below moves when the topics change. */
  function measure() {
    var tallest = 0, now = 0, whole;
    each(topics, function (t, i) {
      var h = t.querySelector('.more').scrollHeight;
      tallest = Math.max(tallest, h);
      if (i === is) { now = t.querySelector('.more').offsetHeight; }
    });
    tell.style.minHeight = '';
    whole = pause.offsetTop + pause.offsetHeight;
    tell.style.minHeight = window.innerWidth > 860 ? '' : Math.ceil(whole - now + tallest) + 'px';
  }

  /* ---- one film, many screens ---- */

  var scene = id('scene'), devices = scene.querySelectorAll('.dev'), hint = id('hint'), film = id('film'), bar = id('time'), beam = id('shine'), current = 0, clock = 28, LENGTH = 90;

  function shine() {
    var d = devices[current], move = 'translate(' + (d.offsetLeft + d.offsetWidth / 2) + 'px, ' + (d.offsetTop + d.offsetHeight / 2 - scene.clientHeight + 210) + 'px)';
    beam.style.webkitTransform = move;
    beam.style.transform = move;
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
    hint.querySelector('b').textContent = devices[n].querySelector('.name').textContent;
    hint.querySelector('span').textContent = devices[n].getAttribute('data-note');
    shine();
    stir(1000);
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

  /* ---- the app for this device comes first ---- */

  if (/Android/.test(navigator.userAgent)) {
    (function () {
      var row = id('apps'), links = row.querySelectorAll('a'), gets = id('gets');
      links[1].className = 'btn main';
      links[0].className = 'btn';
      row.insertBefore(links[1], links[0]);
      gets.insertBefore(id('get-android'), id('get-windows'));
    }());
  }

  /* ---- update log: the list on one side, the chosen update on the other; on phones it unfolds in the list ---- */

  var log = id('log'), updates = log.querySelectorAll('.up');

  function wideLog() { return window.innerWidth > 860; }

  function open(up) {
    each(updates, function (u) { u.open = u === up; });
    stir(300);
  }

  each(updates, function (up) {
    up.querySelector('summary').onclick = function (e) {
      e.preventDefault();
      if (!up.open) { open(up); } else if (!wideLog()) { up.open = false; stir(300); }
    };
  });

  /* As tall as the longest entry, so that the page does not jump while someone reads through them. */
  function fitLog() {
    var tallest = 0, shown = null;
    log.style.minHeight = id('log-list').style.maxHeight = '';
    if (!wideLog()) { return; }
    each(updates, function (u) { if (u.open) { shown = u; } });
    each(updates, function (u) {
      u.open = true;
      tallest = Math.max(tallest, u.querySelector('.card').offsetHeight);
      u.open = u === shown;
    });
    /* Opening one closes the others by itself in newer browsers. */
    if (shown) { shown.open = true; }
    log.style.minHeight = id('log-list').style.maxHeight = tallest + 'px';
    each(updates, function (u) { u.querySelector('.card').style.minHeight = tallest + 'px'; });
  }

  /* Smoothly after a click; at once when the page opens with such an address, where the browser scrolls as well. */
  function goTo(node, smooth) {
    var root = document.documentElement;
    if (!smooth) { root.style.scrollBehavior = 'auto'; }
    window.scrollTo(0, node.getBoundingClientRect().top + window.pageYOffset - (wideLog() ? 0 : 76));
    root.style.scrollBehavior = '';
  }

  /* Links such as #update-10 open that entry. */
  function linked(smooth) {
    var up = /^#update-\d+$/.test(location.hash) && document.querySelector(location.hash);
    if (!up) { return; }
    open(up);
    if (wideLog()) {
      goTo(id('updates'), smooth);
      id('log-list').scrollTop = up.offsetTop - id('log-list').offsetTop - 60;
    } else {
      goTo(up, smooth);
    }
  }
  window.addEventListener('hashchange', function () { linked(false); }, false);
  each(all('a[href^="#update-"]'), function (a) {
    a.onclick = function (e) {
      e.preventDefault();
      history.pushState(null, '', a.getAttribute('href'));
      linked(true);
    };
  });

  /* ---- the bar ---- */

  var tabs = id('dock').querySelectorAll('a'), places = [], reading = null, pointed = null;
  each(tabs, function (tab) { places.push(document.querySelector(tab.getAttribute('href'))); });

  function mark() {
    var tab = pointed || reading;
    each(tabs, function (t) { t.className = t === tab ? 'on' : ''; });
    if (window.Glass) { window.Glass.select(tab); }
  }

  /* The tab of the part that crosses the upper half of the window. */
  function scrolled() {
    var line = window.innerHeight * 0.42, found = null, start = id('start').getBoundingClientRect();
    each(places, function (p, i) { if (p.getBoundingClientRect().top < line) { found = tabs[i].offsetWidth ? tabs[i] : null; } });
    /* The panel to get Rustflix has no tab, it has the white button. */
    if (start.top < line && start.bottom > line) { found = null; }
    if (found === reading) { return; }
    reading = found;
    each(tabs, function (t) { if (t === found) { t.setAttribute('aria-current', 'true'); } else { t.removeAttribute('aria-current'); } });
    mark();
  }

  if (window.matchMedia && window.matchMedia('(hover: hover)').matches) {
    each(tabs, function (t) { t.onmouseenter = function () { pointed = t; mark(); }; });
    id('dock').onmouseleave = function () { pointed = null; mark(); };
  }

  /* What the glass sees behind it, from back to front. The colours are those of page.css. */
  function behind() {
    var parts = [], sign = star;
    function add(query, look) { each(all(query), function (node) { var part = {}, k; for (k in look) { if (look.hasOwnProperty(k)) { part[k] = look[k]; } } part.node = node; parts.push(part); }); }
    function wash(c, w, h, base, spots) {
      var g = c.createLinearGradient(base[0] * w, 0, 0, h);
      each(base[1], function (color, i) { g.addColorStop(i / (base[1].length - 1), color); });
      c.fillStyle = g;
      c.fillRect(0, 0, w, h);
      each(spots, function (s) {
        c.save();
        c.translate(s[0] * w, s[1] * h);
        c.scale(s[2] * w, s[3] * h);
        g = c.createRadialGradient(0, 0, 0, 0, 0, 1);
        g.addColorStop(0, 'rgba(' + s[4] + ', ' + s[5] + ')');
        g.addColorStop(1, 'rgba(' + s[4] + ', 0)');
        c.fillStyle = g;
        c.fillRect(-9, -9, 18, 18);
        c.restore();
      });
    }
    add('.lamp img', {});
    add('.screen', { radius: 24, paint: function (c, w, h) { wash(c, w, h, [0, ['#15151a', '#0c0c10']], []); } });
    add('#shots img', { radius: 16, fades: true });
    add('.mill', { radius: 24, paint: function (c, w, h) { wash(c, w, h, [0.6, ['#1b2f86', '#4a68c8', '#86a6ee']], [[1, 0, 0.78, 0.9, '127, 214, 221', 1], [0, 1, 0.8, 0.8, '13, 26, 85', 1]]); } });
    add('.hand', { radius: 24, paint: function (c, w, h) { wash(c, w, h, [0, ['#0c1f70', '#3a55b4']], [[0.24, 0.08, 0.6, 0.6, '127, 170, 255', 0.7], [0.88, 0.94, 0.5, 0.6, '96, 222, 212', 0.5]]); } });
    add('.cell', { radius: 30, solid: [0.04, 0.04, 0.06, 1] });
    add('.files li, .out', { solid: [1, 1, 1, 1] });
    add('.pc', { radius: 28, paint: function (c, w, h) { wash(c, w, h, [0, ['#0d2174', '#4f68c0']], []); if (sign.width) { c.drawImage(sign, w * 0.24, h * 0.12, w * 0.52, h * 0.52); } } });
    add('.scene', { radius: 28, paint: function (c, w, h) { wash(c, w, h, [0, ['#0c0c11', '#14141b', '#0e0e13']], []); } });
    add('#shine', { paint: function (c, w, h) { wash(c, w, h, [0, ['rgba(0, 0, 0, 0)', 'rgba(0, 0, 0, 0)']], [[0.5, 0.5, 0.49, 0.49, '248, 146, 128', 0.5], [0.5, 0.5, 0.36, 0.36, '168, 98, 176', 0.4]]); } });
    add('.dev .case', { solid: [0.06, 0.06, 0.08, 1] });
    add('.ipad .case', { solid: [0.76, 0.77, 0.8, 1] });
    add('#film', { paint: function (c, w, h) { wash(c, w, h, [0, ['#141c52', '#5b3f86', '#d9687a', '#241b46', '#0d0a1f']], [[0.74, 0.32, 0.2, 0.34, '255, 225, 190', 0.8]]); } });
    add('.ready', { radius: 32, paint: function (c, w, h) { wash(c, w, h, [0, ['#0c1f70', '#2a429c', '#5069c4']], [[0.5, 0.17, 0.42, 0.42, '120, 146, 232', 0.8]]); } });
    add('.ready .star', { paint: function (c, w, h) { if (sign.width) { c.drawImage(sign, 0, 0, w, h); } } });
    add('.ready .get', { solid: [0.013, 0.023, 0.086, 0.42] });
    each([['new', '92, 138, 255'], ['better', '64, 190, 176'], ['fixed', '236, 150, 84']], function (kind) {
      add('.' + kind[0] + ' .card', { radius: 26, paint: function (c, w, h) { wash(c, w, h, [0, ['#15151b', '#121217']], [[0.9, 0, 0.7, 0.7, kind[1], 0.4]]); } });
    });
    add('.ask details', { solid: [0.055, 0.055, 0.058, 0.055] });
    add('h1, h2, h3, .topic button', {});
    add('main .btn.main', { solid: [1, 1, 1, 1] });
    return parts;
  }

  /* The start of the page as the glass sees it: the light, darker towards the text, as in page.css. */
  var sky = {
    height: function () { return glass.clientHeight; },
    paint: function (c, w, h, top, high) {
      var full = glass.clientHeight, k = H / full, small = W < 301, y = (top + high / 2) / full, from = Math.max(0, top), g;
      var fade = small ? (y < 0.34 ? 0 : y < 0.47 ? (y - 0.34) / 0.13 * 0.74 : 0.74 + (y - 0.47) / 0.51 * 0.26) : (y - 0.52) / 0.46;
      c.globalAlpha = 1;
      c.fillStyle = '#08080a';
      c.fillRect(0, 0, w, h);
      c.drawImage(canvas, 0, from * k, W, Math.max(1, Math.min(H - from * k, (top + high - from) * k)), 0, (from - top) / high * h, w, (top + high - from) / high * h);
      if (!small) {
        g = c.createLinearGradient(0, 0, w, 0);
        g.addColorStop(0, 'rgba(8, 8, 10, .84)');
        g.addColorStop(0.3, 'rgba(8, 8, 10, .6)');
        g.addColorStop(0.62, 'rgba(8, 8, 10, 0)');
        c.fillStyle = g;
        c.fillRect(0, 0, w, h);
      }
      c.fillStyle = 'rgba(8, 8, 10, ' + Math.max(0, Math.min(1, fade)) + ')';
      c.fillRect(0, 0, w, h);
    }
  };

  /* ---- the connections people share ---- */

  (function () {
    var box = id('tiles'), wait = id('tiles-wait'), xhr = new XMLHttpRequest(), kinds = { site: 'Website or API', stremio: 'Stremio add-on', m3u: 'Playlist' };
    /* The list comes from other people, so everything in it is set as text and never as HTML. */
    function el(tag, text, parent) { var n = document.createElement(tag); if (text) { n.appendChild(document.createTextNode(text)); } parent.appendChild(n); return n; }
    function copy(code, button) {
      var field = document.createElement('textarea'), done = false;
      field.value = code;
      field.setAttribute('readonly', 'readonly');
      field.style.cssText = 'position:fixed;top:0;left:-999px';
      document.body.appendChild(field);
      field.focus();
      field.setSelectionRange(0, code.length);
      try { done = document.execCommand('copy'); } catch (e) { /* the app has the list as well */ }
      document.body.removeChild(field);
      button.firstChild.nodeValue = done ? 'Copied. Paste it in Rustflix' : 'Add it inside Rustflix';
      setTimeout(function () { button.firstChild.nodeValue = 'Copy code'; }, 4000);
    }
    function tile(c) {
      var part = el('div', '', box), inside = el('div', '', part), name = String(c.name || ''), base = (c.blueprint && c.blueprint.base_url) || '', button;
      part.className = 'tile';
      inside.className = 'tile-in';
      el('i', name.charAt(0).toUpperCase(), inside).setAttribute('aria-hidden', 'true');
      el('h3', name, inside);
      el('p', String(c.about || ''), inside);
      el('small', (kinds[c.kind] || c.kind) + ' \u00b7 ' + String(base).replace(/^https?:\/\/(www\.)?/, '').replace(/\/.*$/, ''), inside);
      if (c.code) {
        button = el('button', 'Copy code', inside);
        button.type = 'button';
        button.onclick = function () { copy(String(c.code), button); };
      }
    }
    xhr.open('GET', 'https://raw.githubusercontent.com/T4fs/rustflix/connections/connections.json', true);
    xhr.onload = function () {
      var list = null;
      try { list = JSON.parse(xhr.responseText).connections; } catch (e) { list = null; }
      if (xhr.status !== 200 || !list) { return; }
      box.removeChild(wait);
      each(list.slice(-60).reverse(), tile);
      (function () {
        var part = el('div', '', box), a = el('a', '', part);
        part.className = 'tile';
        a.className = 'tile-in open';
        a.href = 'https://github.com/T4fs/rustflix/issues/new?template=connection.yml';
        el('i', '+', a).setAttribute('aria-hidden', 'true');
        el('h3', 'Yours could be here', a);
        el('p', 'Suggest a source that may be shared. It appears once it has been reviewed.', a);
      }());
      wide = 0;
      resized();
      stir(400, true);
    };
    xhr.onerror = function () { wait.firstChild.nodeValue = 'The list cannot be loaded right now. You also find it in Rustflix under Settings, Others\u2019 Connections.'; };
    xhr.send();
  }());

  /* ---- start ---- */

  var wide = 0;
  function resized() {
    /* Phones report a new height whenever their address bar hides; only a new width matters. */
    if (window.innerWidth === wide) { return; }
    wide = window.innerWidth;
    size();
    measure();
    fitLog();
    shine();
    draw(window.performance.now());
    scrolled();
  }
  window.addEventListener('scroll', scrolled, false);
  window.addEventListener('resize', resized, false);
  window.addEventListener('load', function () { bring(1); bring(2); wide = 0; resized(); linked(false); setTimeout(function () { linked(false); }, 120); stir(400, true); }, false);
  pause.hidden = false;
  hold(calm);
  show(0);
  resized();
  if (window.Glass) { window.Glass.start([id('brand'), id('dock'), id('code')], behind(), sky); mark(); }
  if (!calm) { window.requestAnimationFrame(loop); }
}());
