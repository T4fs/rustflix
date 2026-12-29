/* Title page with the player. The <video> element plays HLS or MP4 by itself; where it cannot play HLS, RF.hls helps. */

RF.pages.watch = function (root, route) {
  var source = route.parts[1], item = route.parts[2];
  var details = null, order = [], episode = null, streams = [], stream = null;
  var mode = 'direct', audio = 0, dub = '', subtitle = -1, wantSeek = 0;
  /* Streams that have been tried converted, and those that did not play at all. */
  var tried = {}, broken = {}, again = false, ahead = {};
  var watched = {}, positions = {}, heart = null, checkTimer = null, lateTimer = null, video, helper = null, streamRequest = null, matches = [], series = [];
  var stage = RF.el('div.stage-in'), now = RF.el('div.now'), seasonBox = RF.el('section.seasons'), strip = RF.el('div.strip'), about = RF.el('div.about');
  /* On wide screens the episodes stand beside the player, otherwise below. */
  var drawer = RF.el('section.drawer'), layout = RF.el('div.watch', null, [
    RF.el('div.watch-main', null, [RF.el('div.stage', null, stage), now, seasonBox, strip, about]), drawer
  ]);

  root.appendChild(layout);

  /* ---- player ---- */

  video = RF.el('video', { id: 'rf-player', controls: 'controls', playsinline: '', 'webkit-playsinline': '', preload: 'metadata' });

  function message(children, picture) {
    var box = stage.querySelector('.stage-msg');
    if (box) { stage.removeChild(box); }
    if (!children) { return; }
    box = RF.el('div.stage-msg', null, [RF.el('div.veil'), RF.el('div.in', { role: 'status' }, children)]);
    if (picture) { box.style.backgroundImage = 'url("' + picture + '")'; }
    stage.appendChild(box);
  }

  function stopTranscode(sync) {
    var xhr;
    if (!sync) { RF.post('/api/transcode/stop', { client: RF.client }); return; }
    /* The page is going away; iOS 10 has no sendBeacon, and only a synchronous request still gets out. */
    try {
      xhr = new XMLHttpRequest();
      xhr.open('POST', '/api/transcode/stop', false);
      xhr.setRequestHeader('Content-Type', 'application/json');
      xhr.send(JSON.stringify({ client: RF.client }));
    } catch (e) { /* the server stops it after 45 seconds anyway */ }
  }

  function unload() {
    clearTimeout(checkTimer);
    clearTimeout(lateTimer);
    if (helper) { helper.stop(); helper = null; }
    video.pause();
    while (video.firstChild) { video.removeChild(video.firstChild); }
    video.removeAttribute('src');
    video.load();
  }

  function seek() {
    if (!wantSeek || !(video.duration > 0)) { return; }
    if (Math.abs(video.currentTime - wantSeek) > 4 && wantSeek < video.duration - 5) { video.currentTime = wantSeek; } else { wantSeek = 0; }
  }

  function showSubtitle() {
    var i;
    for (i = 0; i < video.textTracks.length; i++) { video.textTracks[i].mode = i === subtitle ? 'showing' : 'disabled'; }
  }

  function begin() {
    var promise;
    setTimeout(showSubtitle, 0);
    promise = video.play();
    /* Without a fresh tap iOS refuses to start; its own play button is visible then. */
    if (promise && promise['catch']) { promise['catch'](function () {}); }
    hurry();
  }

  /* No picture for this long means the server does not answer. A video that waits for a tap is not late, and
     converting takes longer. */
  function hurry() {
    clearTimeout(lateTimer);
    lateTimer = setTimeout(function () {
      if (stream && !video.paused && !video.ended && video.readyState < 3) { recover(stream.label + ' does not answer.', true); }
    }, mode === 'safe' ? 60000 : stream.works ? 15000 : 20000);
  }

  function play(next, nextMode, at) {
    var url, i, t, hls;
    if (stream && mode === 'safe' && (next !== stream || nextMode !== 'safe')) { stopTranscode(); }
    stream = next;
    mode = nextMode;
    wantSeek = at || 0;
    message(null);
    unload();
    if (!video.parentNode) { stage.appendChild(video); }
    url = mode === 'safe' ? stream.safe_url + RF.query({ client: RF.client, audio: audio, t: wantSeek ? Math.floor(wantSeek) : '' }) : stream.direct_url;
    hls = /\.m3u8/.test(url) && !RF.hls.own;
    if (hls && !RF.hls.helped) {
      message([RF.el('p', null, 'This browser cannot play HLS video. Open Rustflix in a current Firefox, Chrome, Edge or Safari.')]);
      return;
    }
    if (subtitle >= stream.subtitles.length) { subtitle = -1; }
    for (i = 0; i < stream.subtitles.length; i++) {
      t = stream.subtitles[i];
      video.appendChild(RF.el('track', { kind: 'subtitles', src: t.url, label: t.label, srclang: t.language || 'en' }));
    }
    if (hls) {
      helper = RF.hls.play(video, url, wantSeek, begin, function (silent) { recover(silent ? stream.label + ' does not answer.' : 'This stream does not play directly.', silent); });
    } else {
      video.src = url;
      video.load();
      begin();
    }
    controls();
  }

  function position() { return wantSeek || video.currentTime || 0; }

  /* The next server that may still play this, in the language chosen by hand if there was a choice. */
  function another() {
    return streams.filter(function (s) { return !broken[s.id] && s.works !== false && (!dub || !s.audio || s.audio === dub); })[0];
  }

  /* Playback failed. The PC can convert a stream that arrives but does not play here, once per stream. When that does not
     help, or nothing arrives at all (`silent`), the next server gets its turn. */
  function recover(why, silent) {
    var failed = stream, usedMode = mode, next, convert;
    if (!failed) { return; }
    convert = usedMode === 'direct' && failed.safe_url && !tried[failed.id];
    if (!convert || silent) {
      broken[failed.id] = true;
      next = another();
      if (next) {
        RF.toast((silent ? why : failed.label + ' does not play.') + ' Trying ' + next.label + '.');
        start(next, position());
        return;
      }
    }
    if (convert) {
      tried[failed.id] = true;
      RF.toast(why + ' Switching to Safe Transcode.');
      play(failed, 'safe', position());
      return;
    }
    message([RF.el('div.spin'), 'Checking what went wrong']);
    var url = usedMode === 'safe' ? failed.safe_url + RF.query({ client: RF.client, audio: audio }) : '/api/streams/' + failed.id + '/check';
    RF.get(url, null, RF.live(function (error, data) {
      if (stream !== failed) { return; }
      var text = error ? error.message : (data && data.problem) || 'The video stopped with an error.';
      message([
        RF.el('p', null, streams.length > 1 ? 'None of the servers plays this right now. ' + text : text),
        RF.el('button.btn', { type: 'button', onclick: function () { loadStreams(position()); } }, 'Try again')
      ]);
    }));
  }

  /* The video may have no sound at all, or sound this browser cannot play. Only the PC can tell. */
  function findSound() {
    var quiet = stream;
    if (tried[quiet.id] || !quiet.safe_url) { return; }
    RF.get('/api/streams/' + quiet.id + '/check', null, RF.live(function (error, data) {
      if (!error && stream === quiet && mode === 'direct' && data.details.audio.length) { recover('This browser cannot play the sound.'); }
    }));
  }

  video.onloadedmetadata = seek;
  video.oncanplay = seek;
  video.onwaiting = hurry;
  video.onplaying = function () {
    seek();
    clearTimeout(lateTimer);
    clearTimeout(checkTimer);
    /* Sound without a picture means the video codec is not supported. */
    checkTimer = setTimeout(function () {
      if (mode !== 'direct' || video.paused) { return; }
      if (video.videoWidth === 0) { recover('No picture.'); } else if (helper && helper.silent()) { findSound(); }
    }, 4000);
  };
  video.onerror = function () {
    /* The helper repairs what it can and reports the rest. */
    if (video.getAttribute('src') && !helper) { recover('This stream does not play directly.'); }
  };

  /* ---- progress ---- */

  function label(e) {
    if (!e) { return null; }
    /* Where every season is a title of its own, "S1" would contradict "Season 2" in the name. */
    var place = e.season === 0 ? 'Special ' : details.seasons.length > 1 ? 'S' + e.season + ' E' : 'Episode ';
    return place + e.number + (e.title ? ' · ' + e.title : '');
  }

  function progressBody(at, length, completed) {
    var c = details, picture = (episode && episode.thumbnail) || c.backdrop || c.poster, next = neighbour(1);
    return {
      source_id: source, item_id: item, episode_id: episode ? episode.id : '', episode_label: label(episode), title: c.title,
      poster_url: small(picture), media_type: c.media_type,
      position_secs: at, duration_secs: length, completed: completed,
      /* Continue Watching goes on with it as soon as this one is finished. */
      next: next ? { id: next.id, label: label(next), poster_url: small(next.thumbnail) } : null
    };
  }

  function small(picture) { return picture ? picture.replace('w=1280', 'w=480') : null; }

  /* Looks for the servers of the next episode while the end of this one still plays, so that it opens at once. */
  function prepare() {
    var next = neighbour(1), left = video.duration - video.currentTime, now = new Date().getTime(), known = next && ahead.id === next.id ? ahead : { tries: 0 };
    if (!next || !(left < Math.max(150, video.duration * 0.15))) { return; }
    /* When it did not work, there is still time for two more attempts. */
    if (known.id && !(known.error && known.tries < 3 && now - known.at > 20000)) { return; }
    ahead = { id: next.id, tries: known.tries + 1 };
    ahead.request = RF.get('/api/streams', { source: source, item: item, episode: next.id, webm: RF.webm() }, RF.live(function (error, list) {
      if (ahead.id !== next.id) { return; }
      ahead.request = null;
      ahead.error = error;
      ahead.list = list;
      ahead.at = new Date().getTime();
      if (ahead.wanted) { ahead.wanted(); }
    }));
  }

  function save(sync) {
    var length = video.duration, at = video.currentTime, body, xhr;
    /* Live channels have no end and nothing to resume. */
    if (!details || !stream || wantSeek || !(length > 0) || length === Infinity || at < 5) { return; }
    body = progressBody(at, length, video.ended);
    positions[body.episode_id] = at;
    if (length > 60 && at >= length * 0.93) { markWatched(body.episode_id); }
    if (sync) {
      try {
        xhr = new XMLHttpRequest();
        xhr.open('POST', '/api/progress', false);
        xhr.setRequestHeader('Content-Type', 'application/json');
        xhr.send(JSON.stringify(body));
      } catch (e) { /* the last heartbeat is at most 10 seconds old */ }
    } else {
      RF.post('/api/progress', body);
    }
  }

  function markWatched(id) {
    if (watched[id]) { return; }
    watched[id] = true;
    if (id) { drawEpisodes(); }
  }

  heart = setInterval(function () { if (!video.paused) { save(); prepare(); } }, 10000);
  video.onpause = function () { save(); };
  video.onended = function () {
    var next = neighbour(1);
    save();
    if (next) { choose(next, true); }
  };

  function leaving() {
    save(true);
    if (mode === 'safe' && stream) { stopTranscode(true); }
  }
  window.addEventListener('pagehide', leaving, false);

  /* ---- controls below the player ---- */

  function line(name, pills) {
    var box = RF.el('div.opts'), i;
    for (i = 0; i < pills.length; i++) { if (pills[i]) { box.appendChild(pills[i]); } }
    return RF.el('div.strip-line', null, [RF.el('span.label', null, name), box]);
  }

  function pill(text, on, action) {
    return RF.el('button.pill' + (on ? '.on' : ''), { type: 'button', 'aria-pressed': on ? 'true' : 'false', onclick: action }, text);
  }

  function kinds() {
    var found = {}, i;
    for (i = 0; i < streams.length; i++) { if (streams[i].audio) { found[streams[i].audio] = true; } }
    return found.sub && found.dub ? ['sub', 'dub'] : [];
  }

  function drawNow() {
    var next = neighbour(1);
    RF.clear(now);
    now.appendChild(RF.el('div.now-text', null, [RF.el('h1', null, details.title), RF.facts(details, label(episode))]));
    now.appendChild(RF.el('div.btns', null, [
      RF.listButton(details, details.in_my_list),
      next ? RF.el('button.btn', { type: 'button', onclick: function () { choose(next, true); } }, ['Next Episode', RF.icon('right')]) : null
    ]));
  }

  /* The server chosen by hand is the first choice for this source from now on, on every device. */
  function prefer(s) {
    if (s.favourite) { return; }
    RF.post('/api/streams/server', { source: source, label: s.label }, RF.live(function (error) {
      if (error) { return; }
      streams.forEach(function (x) { x.favourite = x.label === s.label; });
      controls();
      RF.toast(s.label + ' is now your default server');
    }));
  }

  function controls() {
    var servers = [], modes = [], subs = [], tracks = [], i, both = kinds();
    RF.clear(strip);
    if (!details) { return; }
    streams.forEach(function (s) {
      if (both.length && dub && s.audio && s.audio !== dub) { return; }
      var name = (s.favourite ? '★ ' : '') + s.label + (s.quality && s.label.indexOf(s.quality) < 0 ? ' ' + s.quality : '');
      servers.push(pill(name, s === stream, function () {
        prefer(s);
        broken = {};
        start(s, position());
      }));
    });
    for (i = 0; i < matches.length; i++) {
      servers.push(RF.link('a.pill', RF.watchPath(matches[i].source_id, matches[i].item_id), {}, 'On ' + matches[i].source_name));
    }
    if (servers.length) { strip.appendChild(line('Server', servers)); }
    if (stream) {
      if (stream.direct_url) {
        modes.push(pill('Direct Proxy (Fast)', mode === 'direct', function () { if (mode !== 'direct') { tried[stream.id] = true; play(stream, 'direct', position()); } }));
      }
      if (stream.safe_url) {
        modes.push(pill('Safe Transcode', mode === 'safe', function () { if (mode !== 'safe') { play(stream, 'safe', position()); } }));
      }
      strip.appendChild(line('Playback', modes));
      if (mode === 'safe' && stream.recommended === 'safe' && stream.reason) {
        strip.appendChild(RF.el('div.note', null, stream.reason + ', so the ' + RF.machine() + ' converts it while you watch.'));
      }
      if (stream.audio_tracks.length > 1 && stream.safe_url) {
        stream.audio_tracks.forEach(function (t) {
          tracks.push(pill(t.label, mode === 'safe' ? audio === t.index : t.index === 0, function () { audio = t.index; play(stream, 'safe', position()); }));
        });
        strip.appendChild(line('Sound', tracks));
      }
    }
    if (both.length) {
      strip.appendChild(line('Audio', both.map(function (k) {
        return pill(k === 'dub' ? 'Dub' : 'Sub', (dub || (stream && stream.audio)) === k, function () {
          var match = streams.filter(function (s) { return s.audio === k; })[0];
          dub = k;
          broken = {};
          if (match) { start(match, position()); }
        });
      })));
    }
    if (stream && stream.subtitles.length) {
      subs = [['-1', 'Off']];
      for (i = 0; i < stream.subtitles.length; i++) { subs.push([String(i), stream.subtitles[i].label]); }
      strip.appendChild(line('Subtitles', [RF.el('div.short', null, RF.select('Subtitles', subs, String(subtitle), function (v) {
        subtitle = parseInt(v, 10);
        RF.store.set('rf-sub', subtitle >= 0 ? (stream.subtitles[subtitle].language || '') : '');
        showSubtitle();
      }))]));
    }
  }

  /* ---- streams ---- */

  function start(s, at) {
    var preferred = (RF.settings && RF.settings.playback_mode) || 'auto', wanted;
    wanted = preferred === 'auto' ? s.recommended : preferred;
    if (wanted === 'safe' && !s.safe_url) { wanted = 'direct'; }
    if (wanted === 'direct' && !s.direct_url) { wanted = 'safe'; }
    if (!s.direct_url && !s.safe_url) {
      stream = s;
      unload();
      message([RF.el('p', null, (s.reason || 'This stream needs converting') + '. That needs FFmpeg on the ' + RF.machine() + '.')]);
      controls();
      return;
    }
    if (s !== stream) { audio = 0; }
    play(s, wanted, at);
  }

  function pickSubtitle(s) {
    var language = RF.store.get('rf-sub'), i;
    subtitle = -1;
    for (i = 0; language && i < s.subtitles.length; i++) { if (s.subtitles[i].language === language) { subtitle = i; return; } }
  }

  function loadStreams(at) {
    var ready = episode && ahead.id === episode.id ? ahead : {};
    if (streamRequest && streamRequest !== ready.request) { streamRequest.abort(); }
    if (ahead.request && ahead !== ready) { ahead.request.abort(); }
    streamRequest = ready.request || null;
    if (stream) { unload(); }
    streams = [];
    stream = null;
    tried = {};
    broken = {};
    message([RF.el('div.spin'), again ? 'The site did not answer. Trying once more.' : 'Finding streams. Some sites take up to 20 seconds.']);
    controls();
    function arrived(error, list) {
      var first;
      if (error) {
        /* Often a second attempt is all it takes. */
        if (!again && /upstream|timeout|http/.test(error.code)) {
          again = true;
          loadStreams(at);
          return;
        }
        again = false;
        message([RF.el('p', null, error.message), RF.el('button.btn', { type: 'button', onclick: function () { loadStreams(at); } }, 'Try again')]);
        controls();
        return;
      }
      again = false;
      streams = list;
      first = list.filter(function (s) { return dub && s.audio === dub; })[0] || list[0];
      pickSubtitle(first);
      start(first, at);
    }
    if (ready.request) {
      /* Already on its way. */
      ready.wanted = function () { streamRequest = null; ahead = {}; arrived(ready.error, ready.list); };
      return;
    }
    ahead = {};
    /* The addresses of some sites do not last long. */
    if (ready.list && new Date().getTime() - ready.at < 600000) { arrived(null, ready.list); return; }
    streamRequest = RF.get('/api/streams', { source: source, item: item, episode: episode ? episode.id : '', webm: RF.webm() }, RF.live(function (error, list) {
      streamRequest = null;
      arrived(error, list);
    }));
  }

  /* ---- episodes ---- */

  function neighbour(step) {
    var i;
    for (i = 0; episode && i < order.length; i++) { if (order[i] === episode) { return order[i + step] || null; } }
    return null;
  }

  function resumeAt() {
    var id = episode ? episode.id : '';
    return watched[id] ? 0 : positions[id] || 0;
  }

  function idle() {
    var at = resumeAt();
    message(RF.el('button.start', { type: 'button', onclick: function () { loadStreams(resumeAt()); } }, [
      RF.el('span.disc', null, RF.icon('play')), RF.el('span', null, at > 5 ? 'Resume at ' + RF.time(at) : 'Play' + (episode ? ' ' + label(episode) : ''))
    ]), details.backdrop || RF.sized(details.poster, 64));
  }

  function choose(next, startNow) {
    save();
    episode = next;
    season = next.season;
    range = Math.floor(inSeason().indexOf(next) / 60);
    again = false;
    history.replaceState(history.state, '', RF.watchPath(source, item) + RF.query({ ep: next.id }));
    drawNow();
    drawSeasons();
    drawEpisodes();
    if (startNow) { loadStreams(resumeAt()); }
  }

  var season = 1, range = 0;

  function inSeason() { return order.filter(function (e) { return e.season === season; }); }

  /* `go` is the address of another title, or what to do for a season inside this one. */
  function seasonCard(name, picture, on, go) {
    var inner = [picture ? RF.el('img', { src: picture, alt: '', onerror: function () { this.style.visibility = 'hidden'; } }) : null, RF.el('b', null, name)];
    var attrs = { 'aria-current': on ? 'true' : null }, spec = on ? '.season.on' : '.season';
    if (typeof go === 'string') { return RF.link('a' + spec, go, attrs, inner); }
    attrs.type = 'button';
    attrs.onclick = go;
    return RF.el('button' + spec, attrs, inner);
  }

  /* Some sources keep all seasons in one title; many list each season, OVA and film as a title of its own. */
  function drawSeasons() {
    var row = RF.el('div.row'), head = RF.el('div.shelf-head', null, [RF.el('h2', null, 'Seasons'), RF.arrow(row, 'Seasons', -1), RF.arrow(row, 'Seasons', 1)]);
    var old = seasonBox.querySelector('.row'), at = old ? old.scrollLeft : 0, on, left;
    if (details.seasons.length > 1) {
      details.seasons.forEach(function (s) {
        var first = s.episodes[0];
        row.appendChild(seasonCard(s.title, (first && first.thumbnail) || details.poster, s.number === season, function () {
          season = s.number;
          range = 0;
          drawSeasons();
          drawEpisodes();
          /* Below the player on the iPad, so bring them into view. */
          if (drawer.offsetTop > seasonBox.offsetTop) { window.scrollTo(0, drawer.offsetTop - 84); }
        }));
      });
    } else {
      series.forEach(function (e) { row.appendChild(seasonCard(e.label, e.poster, e.current, RF.watchPath(source, e.item_id))); });
    }
    RF.clear(seasonBox);
    if (row.childNodes.length < 2) { return; }
    seasonBox.appendChild(head);
    seasonBox.appendChild(row);
    if (row.scrollWidth <= row.clientWidth + 4) { head.className += ' fits'; } else { RF.pull(row); }
    on = row.querySelector('.on');
    /* The row stays where it was, unless the open season would be out of sight. */
    left = on ? on.offsetLeft - row.offsetLeft : at;
    row.scrollLeft = on && (left < at || left + on.offsetWidth > at + row.clientWidth) ? left - 60 : at;
  }

  function drawEpisodes() {
    var list, head, grid, ranges = [], i;
    RF.clear(drawer);
    if (!details || !details.seasons.length) { return; }
    list = inSeason();
    head = RF.el('div.ep-head', null, RF.el('h2', null, 'Episodes'));
    if (list.length > 60) {
      for (i = 0; i * 60 < list.length; i++) { ranges.push([String(i), list[i * 60].number + '–' + list[Math.min(list.length, (i + 1) * 60) - 1].number]); }
      head.appendChild(RF.el('div', { style: 'margin-right:10px' }, RF.select('Episode range', ranges, String(range), function (v) { range = parseInt(v, 10); drawEpisodes(); })));
      list = list.slice(range * 60, (range + 1) * 60);
    }
    grid = RF.el('div.eps');
    list.forEach(function (e) {
      var name = 'Episode ' + e.number, state = watched[e.id] ? 'Watched' : positions[e.id] > 5 ? 'Stopped at ' + RF.time(positions[e.id]) : '';
      grid.appendChild(RF.el('button.ep' + (e === episode ? '.on' : ''), {
        type: 'button', 'aria-label': [name, e.title, state].filter(function (x) { return !!x; }).join(', '), 'aria-current': e === episode ? 'true' : null,
        onclick: function () {
          choose(e, true);
          /* On a phone the video stays in view by itself. */
          if (stage.getBoundingClientRect().top < 0) { window.scrollTo(0, 0); }
        }
      }, RF.el('span.ep-in' + (e.thumbnail ? '.pic' : ''), null, [
        e.thumbnail ? RF.el('img', { src: e.thumbnail, alt: '', onerror: function () { this.style.visibility = 'hidden'; } }) : RF.el('span.no', null, e.number),
        RF.el('span.ep-text', null, [RF.el('b', null, e.title || name), RF.el('em', null, e.title && e.thumbnail ? name + (state ? ' · ' + state : '') : state)]),
        watched[e.id] ? RF.el('i.tick', null, RF.icon('check')) : null
      ])));
    });
    drawer.appendChild(head);
    drawer.appendChild(grid);
    /* Beside the player the list scrolls by itself; show where we are. */
    if (grid.scrollHeight > grid.clientHeight + 4 && grid.querySelector('.on')) { grid.scrollTop = grid.querySelector('.on').offsetTop - 90; }
  }

  /* ---- title information ---- */

  function drawAbout() {
    var genres = RF.el('div'), text = RF.el('div.about-text'), i;
    for (i = 0; i < details.genres.length; i++) { genres.appendChild(RF.el('span.tag', null, details.genres[i])); }
    if (details.synopsis) { text.appendChild(RF.el('p', null, details.synopsis)); }
    if (details.genres.length) { text.appendChild(genres); }
    if (details.cast.length) { text.appendChild(RF.el('p.muted', null, 'With ' + details.cast.join(', '))); }
    RF.clear(about);
    if (text.firstChild) {
      about.appendChild(RF.el('div.about-side', null, RF.picture(details.poster, details.title)));
      about.appendChild(text);
    }
    if (details.related.length) {
      root.appendChild(RF.shelf('More from ' + details.source_name, details.related, function (c) { return RF.card(c, false); }));
    }
  }

  function keys(e) {
    var tag = document.activeElement ? document.activeElement.tagName : '';
    if (!stream || /INPUT|SELECT|TEXTAREA|BUTTON|A|VIDEO/.test(tag) || e.ctrlKey || e.metaKey) { return; }
    if (e.keyCode === 32) { if (video.paused) { video.play(); } else { video.pause(); } }
    else if (e.keyCode === 37) { video.currentTime = Math.max(0, video.currentTime - 10); }
    else if (e.keyCode === 39) { video.currentTime = video.currentTime + 10; }
    else if (e.keyCode === 78 && neighbour(1)) { choose(neighbour(1), true); }
    else { return; }
    e.preventDefault();
  }
  document.addEventListener('keydown', keys, false);

  RF.leave = function () {
    save();
    clearInterval(heart);
    clearTimeout(checkTimer);
    window.removeEventListener('pagehide', leaving, false);
    document.removeEventListener('keydown', keys, false);
    clearTimeout(lateTimer);
    if (streamRequest) { streamRequest.abort(); }
    if (ahead.request) { ahead.request.abort(); }
    if (mode === 'safe' && stream) { stopTranscode(); }
    stream = null;
    video.onerror = null;
    unload();
  };

  function open() {
    /* Fetched now, so it does not delay the start of the video. */
    if (RF.hls.helped) { RF.hls.load(function () {}); }
    message([RF.el('div.spin'), 'Loading']);
    RF.get('/api/details', { source: source, item: item }, RF.live(function (error, data) {
      var i, j, p, wanted, last;
      if (error) { message(null); RF.clear(about).appendChild(RF.failure(error, open)); return; }
      details = data;
      document.title = data.title + ' – Rustflix';
      for (i = 0; i < data.seasons.length; i++) {
        for (j = 0; j < data.seasons[i].episodes.length; j++) {
          data.seasons[i].episodes[j].season = data.seasons[i].number;
          order.push(data.seasons[i].episodes[j]);
        }
      }
      for (i = 0; i < data.progress.length; i++) {
        p = data.progress[i];
        positions[p.episode_id] = p.position_secs;
        if (p.completed) { watched[p.episode_id] = true; }
      }
      wanted = route.params.ep || (data.progress[0] ? data.progress[0].episode_id : '');
      for (i = 0; i < order.length; i++) { if (order[i].id === wanted) { episode = order[i]; } }
      if (!episode && order.length) { episode = order[0]; }
      /* Finished the last one? Offer the one after it. */
      last = episode && watched[episode.id] && !route.params.ep ? neighbour(1) : null;
      if (last) { episode = last; }
      if (episode) { season = episode.season; range = Math.floor(inSeason().indexOf(episode) / 60); }
      RF.light(data.poster || data.backdrop);
      if (!order.length) { layout.className = 'watch solo'; }
      drawNow();
      drawSeasons();
      drawAbout();
      drawEpisodes();
      controls();
      if (route.params.play) {
        history.replaceState(history.state, '', RF.watchPath(source, item) + RF.query({ ep: episode ? episode.id : '' }));
        loadStreams(resumeAt());
      } else {
        idle();
      }
      if (data.seasons.length < 2) {
        RF.get('/api/seasons', { source: source, item: item }, RF.live(function (problem, found) {
          if (!problem && found.length > 1) { series = found; drawSeasons(); }
        }));
      }
      RF.get('/api/crossmatch', { source: source, title: data.title, year: data.year }, RF.live(function (problem, found) {
        if (!problem && found.length) { matches = found; controls(); }
      }));
    }));
  }
  open();
};
