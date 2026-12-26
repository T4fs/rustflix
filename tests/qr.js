// An ordinary scanner has to read the QR codes of web/src/js/35-qr.js.
// Usage: node tests/qr.js   (needs zbarimg from zbar-tools and rsvg-convert from librsvg2-bin)
const { execFileSync } = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path');
const RF = { draw: (box, name, parts) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}"><rect width="100%" height="100%" fill="#fff"/><path d="${parts[0][1].d}"/></svg>` };
new Function('RF', fs.readFileSync(path.join(__dirname, '../web/src/js/35-qr.js'), 'utf8'))(RF);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'qr-'));
const texts = ['http://10.0.0.5:8080', 'http://192.168.31.228:8080', 'http://192.168.100.100:18080', 'http://rustflix.local:8080/settings/devices', 'http://192.168.0.17:8080/' + 'abcdefghij'.repeat(8)];
for (const text of texts) {
  fs.writeFileSync(dir + '/a.svg', RF.qr(text));
  execFileSync('rsvg-convert', ['-w', '300', '-o', dir + '/a.png', dir + '/a.svg']);
  const read = execFileSync('zbarimg', ['-q', '--raw', dir + '/a.png']).toString().trim();
  if (read !== text) { console.error(`The scanner read "${read}" instead of "${text}"`); process.exit(1); }
  console.log('ok', text);
}
