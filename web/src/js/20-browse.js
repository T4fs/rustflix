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
