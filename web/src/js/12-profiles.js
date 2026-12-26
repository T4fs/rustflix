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
