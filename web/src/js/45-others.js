/* Settings: Others' Connections. Every Rustflix keeps its connections on its own device and shows those its owner has
   chosen to the other ones in the same network. */

RF.kinds = { site: 'Website or API', stremio: 'Stremio add-on', m3u: 'M3U playlist' };

RF.tabs.others = function (root) {
  var devices = RF.el('div'), friend = RF.el('div'), mine = RF.el('div'), last = '', timer = null, looked = false;

  /* A connection of somebody else, with the one button that matters. */
  function offer(c, from) {
    var button = RF.el('button.btn.small' + (c.have ? '' : '.main'), { type: 'button', disabled: c.have }, c.have ? [RF.icon('check'), 'Added'] : [RF.icon('plus'), 'Add']);
    button.onclick = function () {
      if (!RF.settings.risk_accepted) { RF.toast('First accept the note under Connections'); RF.go('/settings/connections'); return; }
      RF.busy(button, 'Adding', function (done) {
        RF.post('/api/connections', { kind: c.kind, name: c.name, blueprint: c.blueprint }, function (error) {
          done();
          if (error) { RF.toast(error.message); return; }
          c.have = true;
          button.className = 'btn small';
          button.disabled = true;
          RF.clear(button).appendChild(RF.icon('check'));
          button.appendChild(document.createTextNode('Added'));
          RF.toast(c.name + ' is now in your Rustflix');
          last = '';
          own();
        });
      });
    };
    return RF.el('div.offer', null, [
      RF.mono(c.name),
      RF.el('div.who', null, [RF.el('b', null, c.name), RF.el('span.muted', null, c.host + ' · ' + (RF.kinds[c.kind] || c.kind))]), button
    ]);
  }

  function shelf(s, from) {
    var n = s.connections.length;
    return RF.el('section.panel.peer', null, [
      RF.el('div.peer-head', null, [RF.el('i', null, RF.icon(from ? 'heart' : 'screens')), RF.el('div', null, [RF.el('h2', null, s.name), RF.el('span.muted', null, !n ? 'Shows no connections' : n === 1 ? '1 connection' : n + ' connections')])]),
      RF.el('div', null, s.connections.map(function (c) { return offer(c, from); }))
    ]);
  }

  function nobody() {
    var address = RF.el('input.input', { type: 'text', placeholder: '192.168.1.20:8080', 'aria-label': 'Address of the other Rustflix', autocorrect: 'off', autocapitalize: 'off', spellcheck: 'false' });
    var button = RF.el('button.btn', { type: 'submit' }, 'Look');
    var form = RF.el('form.inline', { onsubmit: function (e) {
      e.preventDefault();
      if (!address.value) { address.focus(); return; }
      RF.busy(button, 'Looking', function (done) {
        RF.get('/api/nearby', { address: address.value }, RF.live(function (error, data) {
          done();
          if (error) { RF.toast(error.message); return; }
          RF.clear(friend).appendChild(shelf(data.others[0]));
        }));
      });
    } }, [address, button]);
    return RF.el('section.panel.lonely', null, [
      RF.el('div.radar', { 'aria-hidden': 'true' }, [RF.el('i'), RF.el('i'), RF.el('span', null, RF.icon('screens'))]),
      RF.el('h2', null, looked ? 'No other Rustflix yet' : 'Looking around'),
      RF.el('p', null, 'As soon as another PC or phone in this network runs Rustflix, it appears here with everything its owner shows.'),
      RF.el('details', null, [RF.el('summary', null, 'It is running, but does not appear'), RF.el('p.muted', null, 'Some routers keep devices from finding each other. Then enter the address the other Rustflix shows under Devices.'), form])
    ]);
  }

  function look() {
    clearTimeout(timer);
    RF.get('/api/nearby', null, RF.live(function (error, data) {
      var now = JSON.stringify([error, data && data.others]);
      /* Drawn anew only when something changed: an open field must keep what was typed. */
      if (now !== last) {
        last = now;
        RF.clear(devices);
        if (error) { devices.appendChild(RF.failure(error, look)); return; }
        looked = true;
        if (data.others.length) { data.others.forEach(function (s) { devices.appendChild(shelf(s)); }); } else { devices.appendChild(nobody()); }
      }
      timer = setTimeout(RF.live(look), 6000);
    }));
  }

  /* What this device shows, and the same as a text for friends elsewhere. */
  function own() {
    RF.get('/api/connections', null, RF.live(function (error, rows) {
      var name = RF.el('input.input', { type: 'text', maxlength: '40', value: RF.settings.device_name }), list = RF.el('div'), copy;
      function shared() { return rows.filter(function (c) { return c.shared; }).length; }
      function label() {
        copy.disabled = !shared();
        RF.clear(copy).appendChild(RF.icon('copy'));
        copy.appendChild(document.createTextNode('Copy code for a friend'));
      }
      if (error) { RF.clear(mine).appendChild(RF.failure(error, own)); return; }
      copy = RF.el('button.btn', { type: 'button', onclick: function () {
        RF.get('/api/shared/code', null, function (problem, data) {
          if (problem) { RF.toast(problem.message); return; }
          RF.copy(data.code, 'Code copied. Send it to a friend.');
        });
      } });
      name.onchange = function () {
        RF.post('/api/settings', { device_name: name.value }, function (problem) {
          RF.toast(problem ? problem.message : 'Others now see this device as ' + (name.value || 'its usual name'));
          RF.loadSettings(function () {});
        });
      };
      rows.forEach(function (c) {
        var line = RF.checkbox(' ', c.shared, function (on) {
          RF.request('PUT', '/api/connections/' + c.id, { shared: on }, function (problem) {
            if (problem) { RF.toast(problem.message); line.box.checked = !on; return; }
            c.shared = on;
            label();
            RF.toast(on ? 'Others in this network can see ' + c.name : c.name + ' is hidden again');
          });
        });
        line.className += ' switch';
        line.box.setAttribute('aria-label', 'Show ' + c.name + ' to others');
        list.appendChild(RF.el('div.offer', null, [RF.mono(c.name), RF.el('div.who', null, [RF.el('b', null, c.name), RF.el('span.muted', null, c.base_url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/.*$/, ''))]), line]));
      });
      label();
      RF.clear(mine).appendChild(RF.el('section.panel', null, [
        RF.el('h2', null, 'What you show to others'),
        RF.el('p', null, rows.length ? 'Nothing is visible until you switch it on. Cookies, keys and what you watch always stay on this device.' : 'Once you have connections of your own, you choose here which of them others may see.'),
        list, rows.length ? RF.el('div.half.top', null, [RF.el('div', null, RF.field('Name of this device', name))]) : null,
        rows.length ? copy : null
      ]));
    }));
  }

  function fromFriend() {
    var text = RF.el('textarea.input.code-in', { placeholder: 'RUSTFLIX1.…', 'aria-label': 'Code from a friend', spellcheck: 'false', autocapitalize: 'off', autocorrect: 'off' });
    var button = RF.el('button.btn', { type: 'submit' }, 'Look inside');
    return RF.el('section.panel', null, [
      RF.el('h2', null, 'A code from a friend'),
      RF.el('p', null, 'Friends in another home can copy their connections as a text and send it with any messenger. Paste it here to see what is in it.'),
      RF.el('form', { onsubmit: function (e) {
        e.preventDefault();
        if (!text.value) { text.focus(); return; }
        if (!RF.settings.risk_accepted) { RF.toast('First accept the note under Connections'); RF.go('/settings/connections'); return; }
        RF.busy(button, 'Reading', function (done) {
          RF.post('/api/shared/code', { code: text.value }, RF.live(function (error, data) {
            done();
            if (error) { RF.toast(error.message); return; }
            text.value = '';
            RF.clear(friend).appendChild(shelf(data, true));
          }));
        });
      } }, [text, button])
    ]);
  }

  root.appendChild(RF.el('p.lead', null, 'See what other people in your home have connected and add it with one click. There is no server in between: every connection stays on the device of its owner.'));
  root.appendChild(devices);
  root.appendChild(friend);
  root.appendChild(mine);
  root.appendChild(fromFriend());
  RF.leave = function () { clearTimeout(timer); };
  devices.appendChild(nobody());
  look();
  own();
};
