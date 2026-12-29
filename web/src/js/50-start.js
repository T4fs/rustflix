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
