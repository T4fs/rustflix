// Joins web/src into web/dist. Usage: node web/build.js (then `node web/check.js`).
// The sources are already ES5, so there is nothing to transpile and nothing extra to download on the iPad.
const fs = require('fs');
const path = require('path');

const src = path.join(__dirname, 'src');
const dist = path.join(__dirname, 'dist');
fs.mkdirSync(dist, { recursive: true });

const files = fs.readdirSync(path.join(src, 'js')).filter((f) => f.endsWith('.js')).sort();
const code = files.map((f) => `/* ${f} */\n${fs.readFileSync(path.join(src, 'js', f), 'utf8').trim()}\n`).join('\n');
fs.writeFileSync(path.join(dist, 'app.js'), `(function () {\n'use strict';\n\n${code}\n}());\n`);
// hls.min.js is hls.js as published. Only browsers that cannot play HLS by themselves load it (see 25-hls.js).
for (const f of ['index.html', 'icon.png', 'hls.min.js']) fs.copyFileSync(path.join(src, f), path.join(dist, f));
// The logo travels inside the stylesheet, so it is there from the first moment.
const logo = `url("data:image/png;base64,${fs.readFileSync(path.join(src, 'logo.png')).toString('base64')}")`;
fs.writeFileSync(path.join(dist, 'app.css'), fs.readFileSync(path.join(src, 'app.css'), 'utf8').replace('url("logo.png")', () => logo));
console.log(`web/dist: ${files.length} scripts, ${(fs.statSync(path.join(dist, 'app.js')).size / 1024).toFixed(0)} KB of JavaScript`);
