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
