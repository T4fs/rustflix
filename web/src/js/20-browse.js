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

/* Shown while there is nothing to watch yet: the three ways to go on. */
RF.welcome = function () {
  var here = RF.machine() === 'phone' ? 'this phone' : 'this PC', url = RF.settings && RF.settings.lan_url;
  function way(path, icon, title, text) {
    return RF.link('a.way', path, {}, [RF.el('i', null, RF.icon(icon)), RF.el('b', null, title), RF.el('span', null, text), RF.icon('right')]);
  }
  return RF.el('div.welcome', null, [
    RF.el('i.star'),
    RF.el('h1', null, 'Welcome to Rustflix'),
    RF.el('p', null, 'Your own streaming home. Add something to watch, then open it on any screen in the house.'),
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
    var i, shelf, items, mixed, ranked, counted = false, note = [];
    if (hero) { hero.stop(); hero = null; }
    RF.clear(root);
    root.className = home.hero.length ? 'page full' : 'page';
    if (home.empty) {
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
    for (i = 0; i < home.shelves.length; i++) {
      items = home.shelves[i].items;
      mixed = RF.shelfSource(items) === '';
      /* Numbers only where the site itself lists by popularity, and only once per page. */
      ranked = !counted && !mixed && items.length > 9 && /trend|popular|top/i.test(home.shelves[i].title);
      counted = counted || ranked;
      root.appendChild(RF.shelf(home.shelves[i].title, items, maker(mixed, ranked), RF.shelfPath(items)));
    }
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

RF.catalogPage = function (type, title) {
  return function (root, route) {
    var p = route.params;
    var page = parseInt(p.page, 10) || 1;
    var wrap = RF.el('div.wrap'), body = RF.el('div'), genreBox = RF.el('div'), sourceBox = RF.el('div');
    function open(changes) {
      var next = { source: p.source, genre: p.genre, sort: p.sort, page: '' }, key;
      for (key in changes) { if (Object.prototype.hasOwnProperty.call(changes, key)) { next[key] = changes[key]; } }
      RF.go('/' + route.name + RF.query(next));
    }
    wrap.appendChild(RF.el('h1.title', null, title));
    wrap.appendChild(RF.el('div.filters', null, [
      sourceBox, genreBox,
      RF.el('div', null, RF.select('Sort', [['', 'Default order'], ['title', 'Title A–Z'], ['year', 'Newest year']], p.sort || '', function (v) { open({ sort: v }); }))
    ]));
    wrap.appendChild(body);
    root.appendChild(wrap);
    RF.get('/api/sources', null, RF.live(function (error, sources) {
      var options = [['', 'All sources']], i;
      for (i = 0; !error && i < sources.length; i++) { options.push([sources[i].id, sources[i].name]); }
      sourceBox.appendChild(RF.select('Source', options, p.source || '', function (v) { open({ source: v, genre: '' }); }));
    }));
    var load = function () {
      RF.clear(body).appendChild(RF.ghost('grid'));
      RF.get('/api/catalog', { type: type, source: p.source, genre: p.genre, sort: p.sort, page: page }, RF.live(function (error, data) {
        var genres = [['', 'All genres']], i;
        RF.clear(body);
        if (error) { body.appendChild(RF.failure(error, load)); return; }
        for (i = 0; i < data.genres.length; i++) { genres.push([data.genres[i], data.genres[i]]); }
        if (p.genre && data.genres.indexOf(p.genre) < 0) { genres.push([p.genre, p.genre]); }
        RF.clear(genreBox);
        if (genres.length > 1) { genreBox.appendChild(RF.select('Genre', genres, p.genre || '', function (v) { open({ genre: v }); })); }
        for (i = 0; i < data.errors.length; i++) { body.appendChild(RF.el('div.note', null, data.errors[i].source + ': ' + data.errors[i].message)); }
        if (data.items.length) {
          RF.grid(body, data.items, !p.source);
        } else {
          body.appendChild(RF.el('div.empty', null, page > 1 ? 'Nothing on this page.' : 'Nothing here yet. Your sources list no ' + title.toLowerCase() + '.'));
        }
        if (page > 1 || data.has_more) {
          body.appendChild(RF.el('div.pager', null, [
            RF.el('button.btn', { type: 'button', disabled: page <= 1, onclick: function () { open({ page: page > 2 ? page - 1 : '' }); } }, 'Prev'),
            RF.el('span', null, 'Page ' + page),
            RF.el('button.btn', { type: 'button', disabled: !data.has_more, onclick: function () { open({ page: page + 1 }); } }, 'Next')
          ]));
        }
      }));
    };
    load();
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
