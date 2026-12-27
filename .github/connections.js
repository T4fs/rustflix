// Puts an approved suggestion on the public list. Usage: node connections.js <event.json> <connections.json>
// The text of an issue comes from anyone, so it is only ever read as data here, never as part of a command.
const fs = require('fs'), zlib = require('zlib');

const SAFE = new Set(['referer', 'origin', 'user-agent', 'accept', 'accept-language']);
const fail = (why) => { console.log('::error::' + why); fs.writeFileSync('answer.txt', 'This could not be added: ' + why); process.exit(1); };
const line = (text, most) => String(text || '').replace(/[\u0000-\u001f\u007f]+/g, ' ').trim().slice(0, most);

/** The answers of the form: "### Name\n\nvalue". */
function answers(body) {
  const out = {};
  for (const part of String(body || '').replace(/\r/g, '').split(/^### /m).slice(1)) {
    const at = part.indexOf('\n');
    out[part.slice(0, at).trim()] = part.slice(at + 1).trim();
  }
  return out;
}

function decode(text) {
  const from = text.indexOf('RUSTFLIX1.');
  if (from < 0) fail('there is no code that starts with RUSTFLIX1.');
  const packed = (/^[A-Za-z0-9_-]+/.exec(text.slice(from + 10).replace(/\s+/g, '')) || [''])[0];
  try {
    return JSON.parse(zlib.gunzipSync(Buffer.from(packed, 'base64url'), { maxOutputLength: 1 << 20 }));
  } catch (e) { return fail('the code is damaged'); }
}

/** The same rule as `place` in src/nearby.rs. */
function place(c) {
  const u = new URL(c.blueprint.base_url);
  return [c.kind, u.hostname.replace(/^www\./, ''), u.port, c.kind === 'site' ? '' : u.pathname.replace(/\/+$/, '') + u.search].join(' ');
}

function add(event, list, today) {
  const form = answers(event.issue.body), shelf = decode(form.Code || '');
  if (!shelf || !Array.isArray(shelf.connections) || shelf.connections.length !== 1) fail('the code has to hold exactly one connection');
  const { kind, blueprint } = shelf.connections[0];
  if (!['site', 'stremio', 'm3u'].includes(kind) || !blueprint || typeof blueprint !== 'object') fail('this kind of source is not known');
  let base;
  try { base = new URL(blueprint.base_url); } catch (e) { fail('the address is not valid'); }
  if (!/^https?:$/.test(base.protocol) || base.username || base.password) fail('the address holds a password or is no web address');
  if (!base.hostname.includes('.') || /^[\d.]+$/.test(base.hostname) || /\.(local|localhost|home|lan|internal)$/.test(base.hostname) || base.hostname.startsWith('[')) fail('the address is not reachable for everyone');
  // Simpler than `personal` in src/nearby.rs, which Rustflix itself has already asked.
  if ([...base.searchParams.keys()].some((k) => /user|pass|pwd|token|key|auth|secret|sig|session|login|account/i.test(k))) fail('the address holds a personal key');
  delete blueprint.allow_private_network;
  for (const k of Object.keys(blueprint.headers || {})) if (!SAFE.has(k.toLowerCase())) delete blueprint.headers[k];
  if (JSON.stringify(blueprint).length > 60000) fail('the rules are too long');
  const name = line(form.Name, 60) || base.hostname;
  // The same as a code, for the website and for older versions.
  const code = 'RUSTFLIX1.' + zlib.gzipSync(JSON.stringify({ id: 'public', name: 'Rustflix', connections: [{ kind, name, blueprint }] }), { level: 9 }).toString('base64url');
  const c = { kind, name, about: line(form['What is in it?'], 200), added: today, blueprint, code };
  const old = list.connections.findIndex((x) => place(x) === place(c));
  if (old >= 0) list.connections.splice(old, 1, c); else list.connections.push(c);
  return c;
}

const [, , eventFile, listFile] = process.argv;
const list = JSON.parse(fs.readFileSync(listFile, 'utf8'));
const c = add(JSON.parse(fs.readFileSync(eventFile, 'utf8')), list, new Date().toISOString().slice(0, 10));
fs.writeFileSync(listFile, JSON.stringify(list, null, 1) + '\n');
fs.writeFileSync('answer.txt', 'Thank you! It is on the list now and appears in every Rustflix within a few minutes.');
console.log(`${c.name}: ${list.connections.length} on the list`);
