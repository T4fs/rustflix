/* HLS where the browser cannot play it by itself, as in Firefox and Zen. There hls.js (hls.min.js, Apache-2.0) feeds the
   <video> element. The iPad, Safari, and current Chrome and Edge have a player of their own and never load it. */

RF.hls = (function () {
  var own = !!document.createElement('video').canPlayType('application/vnd.apple.mpegurl');
  /* Asked for by name, because iOS 10 does not have it. */
  var helped = !own && 'MediaSource' in window;
  var waiting = null;

  /* Calls `done` once the library has arrived, or could not be loaded. */
  function load(done) {
    var script;
    function finish() {
      var list = waiting, i;
      waiting = null;
      for (i = 0; i < list.length; i++) { list[i](); }
    }
    if (window.Hls) { done(); return; }
    if (waiting) { waiting.push(done); return; }
    waiting = [done];
    script = document.createElement('script');
    script.src = '/hls.min.js';
    script.onload = script.onerror = finish;
    document.body.appendChild(script);
  }

  /* The PC may still be converting the wanted piece, and by itself gives up after 40 seconds. */
  function patience(first, retries) {
    var pause = { maxNumRetry: retries, retryDelayMs: 1000, maxRetryDelayMs: 8000 };
    return { 'default': { maxTimeToFirstByteMs: first, maxLoadTimeMs: 120000, timeoutRetry: { maxNumRetry: 1, retryDelayMs: 0, maxRetryDelayMs: 0 }, errorRetry: pause } };
  }

  /* How far the video is loaded, from where it stands. */
  function loadedTo(video) {
    var b = video.buffered, to = 0, i;
    for (i = 0; i < b.length; i++) { if (b.start(i) <= video.currentTime + 0.5) { to = b.end(i); } }
    return to;
  }

  /* A video may end a little before the length its playlist promises, for example when its subtitles are longer. The last
     pieces are then empty or missing. Marks them as gaps; false means this error is something else. */
  function skipRest(player, video, data) {
    var list = player.latestLevelDetails, piece = data.frag, i;
    if (!piece || !list || list.live || list.edge - piece.start > 30 || loadedTo(video) < piece.start - 1) { return false; }
    if (data.details !== 'fragLoadError' && !/no media/.test(data.reason)) { return false; }
    for (i = 0; i < list.fragments.length; i++) {
      /* The tag is what an #EXT-X-GAP in the playlist leaves here; without it hls.js would try again. */
      if (list.fragments[i].sn >= piece.sn) { list.fragments[i].gap = true; list.fragments[i].tagList.push(['GAP']); }
    }
    return true;
  }

  /* Whether only gaps follow what is loaded. hls.js would wait there forever, and the next episode would never start. */
  function complete(player, video) {
    var list = player.latestLevelDetails, last;
    if (!list || list.live) { return false; }
    last = list.fragments.length - 1;
    while (last >= 0 && list.fragments[last].gap) { last--; }
    return last >= 0 && last < list.fragments.length - 1 && loadedTo(video) > list.fragments[last].end - 1;
  }

  /* Plays `url` from `at` seconds. `begin` starts the video once it has a source; `failed` is called when it cannot go on. */
  function play(video, url, at, begin, failed) {
    var player = null, over = false, stopped = false, watch = null, known = false, sound = false;

    /* `silent`: the server sent nothing usable, so there is nothing to convert either. */
    function giveUp(silent) {
      if (over) { return; }
      over = true;
      setTimeout(function () { if (!stopped) { failed(silent === true); } }, 0);
    }

    load(function () {
      var Hls = window.Hls, resume = false, coming = {}, still = 0, last = -1;
      if (over) { return; }
      if (!Hls || !Hls.isSupported()) { giveUp(); return; }
      player = new Hls({
        startPosition: at > 0 ? at : -1,
        /* Live channels have no end. The page relies on that and remembers no position for them. */
        liveDurationInfinity: true,
        maxBufferLength: 60, maxMaxBufferLength: 120, backBufferLength: 60,
        /* Start sharp instead of with the smallest picture. */
        abrEwmaDefaultEstimate: 5000000,
        manifestLoadPolicy: patience(60000, 1), playlistLoadPolicy: patience(60000, 2), fragLoadPolicy: patience(50000, 4), keyLoadPolicy: patience(20000, 3)
      });

      function on(name, what) { player.on(Hls.Events[name], what); }

      /* After damaged data hls.js puts the video together again, and browsers pause it for that. */
      on('MEDIA_DETACHING', function () { resume = !video.paused; });
      on('MEDIA_ATTACHED', function () { if (resume) { resume = false; begin(); } });
      on('BUFFER_CODECS', function (name, tracks) { known = true; sound = sound || !!(tracks.audio || tracks.audiovideo); });

      /* What has been asked for and is not here yet: the playlist, the list of a quality, pieces of picture or sound. */
      function expect(kind, value) {
        return function (name, data) { coming[data.frag ? data.frag.type : kind] = value; };
      }
      on('MANIFEST_LOADING', expect('playlist', true));
      on('MANIFEST_LOADED', expect('playlist', false));
      on('LEVEL_LOADING', expect('level', true));
      on('LEVEL_LOADED', expect('level', false));
      on('FRAG_LOADING', expect('main', true));
      on('FRAG_LOADED', expect('main', false));

      function finish() {
        if (complete(player, video)) { player.trigger(Hls.Events.BUFFER_EOS, {}); }
      }
      on('FRAG_BUFFERED', finish);
      on('ERROR', function (name, data) {
        if (over) { return; }
        if (data.frag) { coming[data.frag.type] = false; }
        if (data.fatal) {
          if (!skipRest(player, video, data)) { giveUp(data.type === Hls.ErrorTypes.NETWORK_ERROR); return; }
          player.startLoad(video.currentTime);
        }
        finish();
      });

      /* The picture stands still and nothing is on its way: too damaged to go on like this. */
      watch = setInterval(function () {
        var idle = !coming.playlist && !coming.level && !coming.main && !coming.audio;
        still = idle && !video.paused && !video.ended && video.readyState < 3 && video.currentTime === last ? still + 1 : 0;
        last = video.currentTime;
        if (still === 3) { giveUp(); }
      }, 5000);

      player.loadSource(url);
      player.attachMedia(video);
      begin();
    });
    return {
      /* The browser found no sound it can play. There may be some, in a format it does not know. */
      silent: function () { return known && !sound; },
      stop: function () {
        over = stopped = true;
        clearInterval(watch);
        if (player) { player.destroy(); player = null; }
      }
    };
  }

  return { own: own, helped: helped, load: load, play: play };
}());

/* WebM as most free films have it. A device that knows it needs no conversion; Safari on older ones does not. */
RF.webm = function () { return document.createElement('video').canPlayType('video/webm; codecs="vp9, opus"') === 'probably' ? 1 : ''; };
