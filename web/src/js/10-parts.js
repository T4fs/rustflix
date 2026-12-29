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
