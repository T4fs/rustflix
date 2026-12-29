// Tries the Android app on an emulator or a connected phone.
// Usage: node tests/phone.js <app.apk> <folder for pictures>
// Build the app with DEBUG=1, so that the page inside it can be inspected. Needs adb, ffmpeg and Node 22 or newer.
const { execFileSync } = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path');

const [apk, shots] = process.argv.slice(2), APP = 'io.github.t4fs.rustflix', base = 'http://127.0.0.1:18080';
const adb = (...a) => execFileSync('adb', a, { maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'pipe'] });
const sh = (c) => adb('shell', c).toString().trim();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const problems = [];
let step = 0, finished = false;
// If the app dies, nothing is left to wait for, and Node would end as if all were well.
process.on('exit', () => { if (!finished) { console.log('\n1 problem(s): the test stopped in the middle, the app is gone'); process.exitCode = 1; } });

function check(name, ok, more) {
  console.log((ok ? 'ok    ' : 'FAILED') + ' ' + name + (more === undefined ? '' : '  ' + (typeof more === 'string' ? more : JSON.stringify(more))));
  if (!ok) problems.push(name);
}
function shot(name) { fs.writeFileSync(path.join(shots, String(++step).padStart(2, '0') + '-' + name + '.png'), adb('exec-out', 'screencap', '-p')); }
async function until(what, limit, every = 250) {
  const began = Date.now();
  for (;;) {
    try { const x = await what(); if (x) return x; } catch (e) { /* not yet */ }
    if (Date.now() - began > limit) return null;
    await sleep(every);
  }
}
async function api(method, p, body) {
  const r = await fetch(base + '/api' + p, { method, headers: { 'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(100000) });
  const text = await r.text();
  return { status: r.status, body: text && /^[[{]/.test(text) ? JSON.parse(text) : text };
}

// ---- a few videos ----
function videos() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'videos-')), films = dir + '/Rustflix Films', shows = dir + '/Rustflix Shows';
  fs.mkdirSync(films); fs.mkdirSync(shows);
  fs.writeFileSync(dir + '/s.srt', '1\n00:00:01,000 --> 00:00:09,000\nA line from inside the file\n');
  const ff = (...a) => execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...a]);
  const wave = (n) => ['-f', 'lavfi', '-i', `gradients=s=1280x720:r=24:d=${n}:speed=0.02:c0=0x16307a:c1=0x6ca4ff:c2=0x08080a:nb_colors=3`, '-f', 'lavfi', '-i', `sine=f=330:d=${n}`];
  const easy = ['-c:v', 'libx264', '-preset', 'veryfast', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-ac', '2', '-movflags', '+faststart'];
  ff(...wave(40), ...easy, films + '/Blue Hour (2021).mp4');
  ff('-f', 'lavfi', '-i', 'testsrc2=s=1920x1080:r=24:d=40', '-f', 'lavfi', '-i', 'sine=f=440:d=40', '-i', dir + '/s.srt', '-c:v', 'libx265', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p10le',
    '-c:a', 'libopus', '-ac', '6', '-c:s', 'srt', '-metadata:s:s:0', 'language=eng', films + '/Hard Case (2024).mkv');
  for (const n of [1, 2]) ff(...wave(12), ...easy, `${shows}/Night Train S01E0${n}.mp4`);
  return dir;
}

// ---- the page inside the app ----
async function inspect() {
  const pid = sh(`pidof ${APP}`).split(' ')[0];
  const socket = await until(() => sh('cat /proc/net/unix').split('\n').map((l) => l.split('@')[1]).find((n) => n && n.trim() === 'webview_devtools_remote_' + pid), 20000);
  adb('forward', 'tcp:19222', 'localabstract:' + socket.trim());
  // It is listed as soon as it has begun to load.
  const page = await until(async () => (await (await fetch('http://127.0.0.1:19222/json')).json()).find((p) => p.type === 'page' && /localhost|127\.0\.0\.1/.test(p.url)), 60000);
  if (!page) throw new Error('the app shows no page: ' + (await (await fetch('http://127.0.0.1:19222/json')).text()).slice(0, 400));
  const ws = new WebSocket(page.webSocketDebuggerUrl), waiting = new Map();
  let id = 0;
  await new Promise((r, x) => { ws.onopen = r; ws.onerror = x; });
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (waiting.has(d.id)) { waiting.get(d.id)(d); waiting.delete(d.id); } };
  const send = (method, params) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  return {
    // The page of an old phone knows no async functions, so everything here is plain ES5.
    run: async (code) => {
      const r = await send('Runtime.evaluate', { expression: `(function () { ${code} })()`, returnByValue: true, userGesture: true });
      if (r.result.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails).slice(0, 300));
      return r.result.result.value;
    },
    close: () => ws.close(),
  };
}

(async () => {
  fs.mkdirSync(shots, { recursive: true });
  const dir = videos();
  console.log('Android', sh('getprop ro.build.version.release'), '| WebView', (sh('dumpsys webviewupdate').match(/Current WebView package.*\(([^)]*)\)/) || [])[1]);
  adb('install', '-r', '-g', apk);
  adb('push', dir + '/Rustflix Films', '/sdcard/Movies/');
  adb('push', dir + '/Rustflix Shows', '/sdcard/Movies/');
  for (const f of ['Rustflix Films/Blue Hour (2021).mp4', 'Rustflix Films/Hard Case (2024).mkv', 'Rustflix Shows/Night Train S01E01.mp4', 'Rustflix Shows/Night Train S01E02.mp4']) {
    sh(`am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d "file:///sdcard/Movies/${encodeURI(f)}"`);
  }
  try { adb('logcat', '-c'); } catch (e) { /* old phones refuse now and then */ }
  adb('forward', 'tcp:18080', 'tcp:8080');

  // Notes of the system would lie over the app: "... isn't responding", because this phone is so slow, and how to leave full screen.
  // Google Play Services updates itself on a fresh phone and takes every app along that has asked it for a font.
  try { sh('pm disable-user --user 0 com.google.android.gms'); } catch (e) { /* not every phone has it */ }
  // Without them the search app crashes over and over, and its message lies over the app.
  try { sh('pm disable-user --user 0 com.google.android.googlequicksearchbox'); } catch (e) { /* the same */ }
  sh('settings put global hide_error_dialogs 1'); sh('settings put secure immersive_mode_confirmations confirmed');

  // On a slow virtual phone the home screen hangs, and the message about it would catch the Back button meant for the app.
  const alone = () => { try { sh('am force-stop com.google.android.apps.nexuslauncher'); } catch (e) { /* not on every phone */ } };
  alone();

  const began = Date.now();
  sh(`am start -n ${APP}/.MainActivity`);
  await sleep(700); shot('start');
  const first = await until(async () => (await api('GET', '/settings')).body, 60000, 100);
  check('the server on the phone answers', !!first, `${((Date.now() - began) / 1000).toFixed(1)} s after the tap`);
  if (!first) throw new Error('no server');
  check('it knows that it runs on a phone', first.machine === 'phone' && first.on_this_pc && first.ffmpeg === 'ready', [first.machine, first.ffmpeg]);
  check('it has an address for other devices', /^http:\/\/(10|192\.168)\.[\d.]+:8080$/.test(first.lan_url || ''), first.lan_url);

  const page = await inspect();
  const title = await until(() => page.run('var h = document.querySelector("h1"); return h && h.innerText'), 20000);
  check('a new app asks what you are into', /into/.test(title || ''), title);
  const seen = 'var t = [].slice.call(document.querySelectorAll(".begin .person")); return t.length === 2 && t.every(function (e) { return getComputedStyle(e).opacity === "1" && e.offsetHeight > 90; }) && t.map(function (e) { return e.innerText; })';
  const tiles = await page.run(seen);
  check('  and both answers can be seen at once', !!tiles, tiles);
  await sleep(1500); shot('welcome');
  await sleep(4000); shot('welcome-later');
  const go = async (p, ready) => { await page.run(`history.pushState({ depth: 1 }, '', ${JSON.stringify(p)}); window.onpopstate(); return 1;`); await until(() => page.run('return !!(' + ready + ')'), 15000); await sleep(1200); };
  await go('/settings/devices', 'document.querySelector(".code svg")'); shot('devices');
  await go('/settings/folders', 'document.querySelector(".pick button")'); shot('folders');

  // ---- folders ----
  const starts = (await api('GET', '/folders?path=')).body.folders;
  check('folders to start from', starts.some((f) => f.name === 'Movies') && starts.some((f) => f.name === 'All folders'), starts.map((f) => f.name));
  const inside = (await api('GET', '/folders?path=' + encodeURIComponent(starts.find((f) => f.name === 'Movies').path))).body.folders;
  check('the folders with videos are listed', inside.length >= 2, inside.map((f) => f.name));
  for (const [f, type] of [['Rustflix Films', 'movie'], ['Rustflix Shows', 'tv']]) {
    const r = await api('POST', '/libraries', { folder_path: '/storage/emulated/0/Movies/' + f, media_type: type });
    check('videos found in ' + f, r.status === 200 && r.body.item_count === 2, r.body);
  }
  await go('/', 'document.querySelector(".hero .cover img")'); await sleep(2500); shot('home');

  // ---- converting with the chip of the phone ----
  const tools = await until(async () => { const d = (await api('GET', '/diagnostics')).body; return d.encoder_speed > 0 && d; }, 60000, 1000) || (await api('GET', '/diagnostics')).body;
  check('the phone encodes H.264', tools.encoder === 'h264_mediacodec' && tools.encoder_speed > 0, `${tools.ffmpeg_version}, ${tools.encoder}, ${tools.encoder_speed}x at 1080p`);
  const source = (await api('GET', '/sources')).body.find((s) => /Films/.test(s.name)).id;
  const items = (await api('GET', `/catalog?type=movie&source=${source}&sort=title`)).body.items;
  const blue = items.find((i) => /Blue/.test(i.title)), hard = items.find((i) => /Hard/.test(i.title));
  const poster = await fetch(base + blue.poster);
  check('a frame of the video serves as its cover', poster.headers.get('content-type') === 'image/jpeg' && (await poster.arrayBuffer()).byteLength > 2000);
  const plain = (await api('GET', `/streams?source=${source}&item=${blue.id}`)).body[0];
  check('an ordinary video plays as it is', plain.recommended === 'direct', plain.reason);
  const part = await fetch(base + plain.direct_url, { headers: { range: 'bytes=0-1' } });
  check('  in pieces, as Safari wants it', part.status === 206);
  const bad = (await api('GET', `/streams?source=${source}&item=${hard.id}`)).body[0];
  check('HEVC with 10 bits and surround sound is converted', bad.recommended === 'safe', bad.reason);
  const line = await (await fetch(base + bad.subtitles[0].url)).text();
  check('  its subtitles are read', /A line from inside/.test(line));
  const list = await (await fetch(`${base}${bad.safe_url}?client=test`)).text();
  const pieces = list.split('\n').filter((l) => l.startsWith('/api/'));
  const t0 = Date.now(), got = [];
  for (const n of [0, 1, 2, 8]) {
    const r = await fetch(base + pieces[n], { signal: AbortSignal.timeout(60000) });
    const file = `${dir}/p${n}.ts`;
    fs.writeFileSync(file, Buffer.from(await r.arrayBuffer()));
    const p = r.ok ? JSON.parse(execFileSync('ffprobe', ['-v', 'error', '-print_format', 'json', '-show_format', '-show_streams', file])) : { error: fs.readFileSync(file, 'utf8') };
    got.push({ n, after: ((Date.now() - t0) / 1000).toFixed(1), codecs: (p.streams || []).map((s) => s.codec_name).join('+'), size: (p.streams || []).map((s) => s.height).find(Boolean), start: p.format && +p.format.start_time, error: p.error });
  }
  check('  pieces of H.264 and AAC arrive', got.every((g) => g.codecs === 'h264+aac'), got);
  check('  and each of them can be read without the others', got.every((g) => g.size > 0));
  check('  at the right places', got.every((g) => Math.abs(g.start - got[0].start - g.n * 4) < 0.6));
  await api('POST', '/transcode/stop', { client: 'test' });

  // ---- encrypted connections, without the certificates of Java ----
  await api('POST', '/connections/accept-risk', {});
  const web = await api('POST', '/connections/inspect', { url: 'https://t4fs.github.io/rustflix/' });
  check('https works', web.status === 200 || !/certificate|connect|sending request|dns/i.test(JSON.stringify(web.body)), JSON.stringify(web.body).slice(0, 160));

  // ---- playing inside the app ----
  // The browser part of an old virtual phone knows no H.264 at all, which no real phone lacks.
  const knows = await page.run(`return document.createElement('video').canPlayType('video/mp4; codecs="avc1.42E01E, mp4a.40.2"')`);
  const film = knows ? check : (name, ok, more) => console.log('skipped ' + name + '  no H.264 here ' + JSON.stringify(more));
  await go(`/watch/${source}/${blue.id}`, 'document.querySelector(".start")'); shot('title');
  await page.run('document.querySelector(".start").click(); return 1;');
  const time = await until(() => page.run('var v = document.querySelector("video"); return v && !v.paused && v.currentTime > 1.5 ? v.currentTime : 0'), 30000);
  film('the app plays a video', !!time, await page.run('var v = document.querySelector("video"), m = document.querySelector(".stage-msg"); return [v && v.currentTime, v && v.videoWidth, v && v.error && v.error.message, m && m.innerText]'));
  shot('playing');
  await go(`/watch/${source}/${hard.id}`, 'document.querySelector(".start")');
  await page.run('document.querySelector(".start").click(); return 1;');
  const converted = await until(() => page.run('var v = document.querySelector("video"); return v && !v.paused && v.currentTime > 1.5 ? v.currentTime : 0'), 60000);
  film('the app plays a converted video', !!converted, await page.run('var v = document.querySelector("video"), m = document.querySelector(".stage-msg"), t = document.getElementById("toast"); return [v && v.currentTime, v && v.videoWidth, m && m.innerText, t && t.innerText]'));
  shot('converted');
  await page.run('var v = document.querySelector("video"); (v.requestFullscreen || v.webkitRequestFullscreen).call(v); return 1;');
  await sleep(4000); shot('full-screen');
  const full = await page.run('return !!(document.fullscreenElement || document.webkitFullscreenElement)');
  check('a video fills the screen', full);
  alone(); await sleep(1500);
  const front = sh('dumpsys window').match(/mCurrentFocus=.*/);
  sh('input keyevent 4');
  const small = await until(async () => !(await page.run('return !!(document.fullscreenElement || document.webkitFullscreenElement)')), 10000);
  await sleep(1000);
  check('Back leaves full screen first', !!small && /watch/.test(await page.run('return location.pathname')), front && front[0]);

  // ---- in the background ----
  sh('input keyevent 3'); await sleep(6000);
  check('the server goes on behind other apps', (await api('GET', '/sources')).status === 200);
  // The home screen may take its time to appear, and only then the app is out of sight.
  check('the video of the app itself pauses', await until(() => page.run('return document.querySelector("video").paused').catch(() => true), 20000));
  const note = sh('dumpsys notification --noredact');
  check('a notification shows the address', note.slice(note.indexOf(APP)).includes(first.lan_url.replace('http://', '')), (note.match(/Other screens open[^\n)]*/) || [])[0]);
  sh('cmd statusbar expand-notifications'); await sleep(2000); shot('notification'); sh('cmd statusbar collapse');
  sh(`am start -n ${APP}/.MainActivity`); await sleep(2000);
  check('coming back shows the same page', /watch/.test(await page.run('return location.pathname')));
  await go('/settings/playback', 'document.querySelector(".panel")'); shot('playback');
  const errors = (await api('GET', '/diagnostics')).body.client_log;
  check('no script errors', errors.length === 0, errors);
  page.close();
})().catch((e) => { problems.push(String(e)); console.error(e); }).finally(() => {
  try { fs.writeFileSync(path.join(shots, 'log.txt'), adb('logcat', '-d', '-v', 'time', 'Rustflix:V', 'AndroidRuntime:E', 'chromium:W', 'DEBUG:E', '*:S')); shot('end'); } catch (e) { /* the phone is gone */ }
  console.log(problems.length ? `\n${problems.length} problem(s): ${problems.join('; ')}` : '\nEverything works.');
  fs.writeFileSync(path.join(shots, 'problems.txt'), problems.join('\n'));
  finished = true;
  process.exit(problems.length ? 1 : 0);
});
