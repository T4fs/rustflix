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
