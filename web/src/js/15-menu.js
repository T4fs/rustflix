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
