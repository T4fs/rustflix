// Proves that web/dist only uses what Safari on iOS 10.3.3 has. Usage: node web/check.js
// Needs the dev dependency acorn (npm install in web/).
const fs = require('fs');
const path = require('path');
const acorn = require('acorn');

const dist = path.join(__dirname, 'dist');
const problems = [];
const report = (file, line, text) => problems.push(`${file}:${line} ${text}`);

// Globals and methods newer than ES5 or missing on iOS 10.3.
const GLOBALS = new Set(['fetch', 'Promise', 'Symbol', 'Map', 'Set', 'WeakMap', 'WeakSet', 'Proxy', 'Reflect', 'BigInt', 'globalThis',
  'AbortController', 'ResizeObserver', 'IntersectionObserver', 'URLSearchParams', 'URL', 'MediaSource', 'queueMicrotask',
  'requestIdleCallback', 'structuredClone', 'TextEncoder', 'TextDecoder', 'PointerEvent', 'BroadcastChannel']);
const METHODS = new Set(['at', 'includes', 'startsWith', 'endsWith', 'padStart', 'padEnd', 'repeat', 'find', 'findIndex', 'findLast', 'flat',
  'flatMap', 'fill', 'fromEntries', 'entries', 'values', 'assign', 'from', 'of', 'matchAll', 'replaceAll', 'trimStart', 'trimEnd', 'finally',
  'append', 'prepend', 'before', 'after', 'replaceWith', 'replaceChildren', 'closest', 'toggleAttribute', 'scrollBy', 'scrollTo',
  'scrollIntoView', 'sendBeacon', 'isConnected', 'showModal', 'allSettled', 'any']);
// window.scrollTo(x, y) with two numbers has always worked; the object form has not.
const allowed = (node) => node.type === 'CallExpression' && node.callee.property.name === 'scrollTo' && node.arguments.length === 2;

function walk(node, parent, visit) {
  if (!node || typeof node.type !== 'string') return;
  visit(node, parent);
  for (const key of Object.keys(node)) {
    const child = node[key];
    if (Array.isArray(child)) child.forEach((c) => walk(c, node, visit));
    else if (child && typeof child.type === 'string') walk(child, node, visit);
  }
}

function checkScript(file, code, firstLine) {
  let ast;
  try {
    ast = acorn.parse(code, { ecmaVersion: 5, locations: true });
  } catch (e) {
    report(file, firstLine + (e.loc ? e.loc.line : 1) - 1, `not ES5: ${e.message}`);
    return;
  }
  walk(ast, null, (node, parent) => {
    const line = firstLine + node.loc.start.line - 1;
    if (node.type === 'Identifier' && GLOBALS.has(node.name)) {
      const isName = parent && ((parent.type === 'MemberExpression' && parent.property === node && !parent.computed) || (parent.type === 'Property' && parent.key === node));
      if (!isName) report(file, line, `${node.name} does not exist on iOS 10`);
    }
    if (node.type === 'CallExpression' && node.callee.type === 'MemberExpression' && !node.callee.computed && METHODS.has(node.callee.property.name) && !allowed(node)) {
      report(file, line, `.${node.callee.property.name}() is newer than ES5 or iOS 10`);
    }
    if (node.type === 'MemberExpression' && !node.computed && node.object.type === 'Identifier' && node.object.name === 'window' && GLOBALS.has(node.property.name)) {
      report(file, line, `window.${node.property.name} does not exist on iOS 10`);
    }
  });
}

const CSS_RULES = [
  [/(?:^|[;{\s])(?:row-|column-|grid-)?gap\s*:/, 'gap'],
  [/aspect-ratio\s*:/, 'aspect-ratio'],
  [/backdrop-filter\s*:/, 'backdrop-filter'],
  [/display\s*:\s*(?:inline-)?grid/, 'CSS Grid'],
  [/(?:^|[;{\s])inset(?:-\w+)*\s*:/, 'inset'],
  [/\b(?:clamp|min|max)\(/, 'clamp()/min()/max()'],
  [/:(?:is|where|has|focus-visible|focus-within)\b/, 'a selector newer than iOS 10'],
  [/\b(?:dvh|svh|lvh)\b/, 'dynamic viewport units'],
  [/scroll-snap-type\s*:|overscroll-behavior\s*:|content-visibility\s*:|accent-color\s*:/, 'a property newer than iOS 10'],
  [/#[0-9a-f]{8}\b|#[0-9a-f]{4}\b/i, 'hex colours with alpha'],
];

function checkCss(file, css) {
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ' ')).replace(/url\("[^"]*"\)/g, 'url()');
  plain.split('\n').forEach((text, i) => {
    for (const [re, name] of CSS_RULES) if (re.test(text)) report(file, i + 1, `uses ${name}`);
    if (/display:\s*(?:inline-)?flex/.test(text) && !/-webkit-box|-webkit-inline-box/.test(text)) report(file, i + 1, 'flex without -webkit- prefix');
    if (/position:\s*sticky/.test(text) && !/-webkit-sticky/.test(text)) report(file, i + 1, 'sticky without -webkit-sticky');
  });
}

checkScript('app.js', fs.readFileSync(path.join(dist, 'app.js'), 'utf8'), 1);
checkCss('app.css', fs.readFileSync(path.join(dist, 'app.css'), 'utf8'));
const html = fs.readFileSync(path.join(dist, 'index.html'), 'utf8');
html.replace(/<script>([\s\S]*?)<\/script>/g, (all, code, at) => {
  checkScript('index.html', code, html.slice(0, at).split('\n').length);
  return all;
});

if (problems.length) {
  console.error(problems.join('\n'));
  console.error(`\n${problems.length} problem(s): the iPad 4 would not run this.`);
  process.exit(1);
}
console.log('OK: ES5 syntax only, no API or CSS missing on iOS 10.3.3.');
