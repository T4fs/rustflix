/* QR codes for web addresses, so another device only has to look at the screen. Written after ISO 18004: byte mode, error
   correction M, versions 1 to 6. That is enough for 106 characters. */
RF.qr = function (text) {
  /* Of each version: bytes for the content, correction bytes per block, blocks. */
  var KINDS = [[16, 10, 1], [28, 16, 1], [44, 26, 1], [64, 18, 2], [86, 24, 2], [108, 16, 4]];
  var version = 0, exp = [], log = [], bits = [], data = [], blocks = [], checks = [], all = [], cells = [], fixed = [], path = '';
  var kind, size, share, value, i, j, k, x, y, at;

  /* ---- arithmetic in the field of 256 elements ---- */
  value = 1;
  for (i = 0; i < 255; i++) {
    exp[i] = value;
    log[value] = i;
    value = value * 2 ^ (value > 127 ? 285 : 0);
  }
  function times(a, b) { return a && b ? exp[(log[a] + log[b]) % 255] : 0; }

  /* The remainder of the block divided by the generator polynomial. */
  function correction(block, n) {
    var gen = [1], rest = [], a, b, first;
    for (a = 0; a < n; a++) {
      gen.push(0);
      for (b = gen.length - 1; b > 0; b--) { gen[b] ^= times(gen[b - 1], exp[a]); }
      rest.push(0);
    }
    for (a = 0; a < block.length; a++) {
      first = block[a] ^ rest.shift();
      rest.push(0);
      for (b = 0; b < n; b++) { rest[b] ^= times(gen[b + 1], first); }
    }
    return rest;
  }

  /* ---- content ---- */
  function put(number, count) { while (count > 0) { count--; bits.push(number >> count & 1); } }
  while (version < 6 && KINDS[version][0] - 2 < text.length) { version++; }
  if (version === 6) { return null; }
  kind = KINDS[version];
  put(4, 4);
  put(text.length, 8);
  for (i = 0; i < text.length; i++) { put(text.charCodeAt(i) & 255, 8); }
  put(0, Math.min(4, kind[0] * 8 - bits.length));
  while (bits.length % 8) { bits.push(0); }
  for (i = 0; i < bits.length; i += 8) {
    value = 0;
    for (j = 0; j < 8; j++) { value = value * 2 + bits[i + j]; }
    data.push(value);
  }
  for (i = 0; data.length < kind[0]; i++) { data.push(i % 2 ? 17 : 236); }
  share = kind[0] / kind[2];
  for (i = 0; i < kind[2]; i++) {
    blocks.push(data.slice(i * share, (i + 1) * share));
    checks.push(correction(blocks[i], kind[1]));
  }
  for (j = 0; j < share; j++) { for (i = 0; i < blocks.length; i++) { all.push(blocks[i][j]); } }
  for (j = 0; j < kind[1]; j++) { for (i = 0; i < checks.length; i++) { all.push(checks[i][j]); } }

  /* ---- the fixed patterns ---- */
  size = 21 + version * 4;
  for (y = 0; y < size; y++) { cells.push([]); fixed.push([]); }
  function set(cx, cy, dark) {
    if (cx >= 0 && cy >= 0 && cx < size && cy < size) { cells[cy][cx] = dark ? 1 : 0; fixed[cy][cx] = true; }
  }
  function square(cx, cy, reach, light) {
    var dx, dy, ring;
    for (dy = -reach; dy <= reach; dy++) {
      for (dx = -reach; dx <= reach; dx++) {
        ring = Math.max(Math.abs(dx), Math.abs(dy));
        set(cx + dx, cy + dy, light.indexOf(ring) < 0);
      }
    }
  }
  for (i = 0; i < size; i++) { set(i, 6, i % 2 === 0); set(6, i, i % 2 === 0); }
  square(3, 3, 4, [2, 4]);
  square(size - 4, 3, 4, [2, 4]);
  square(3, size - 4, 4, [2, 4]);
  if (version) { square(size - 7, size - 7, 2, [1]); }
  /* Correction M with mask 0, protected by a code of its own. */
  value = 0;
  for (i = 0; i < 10; i++) { value = value << 1 ^ (value >> 9) * 0x537; }
  value = value ^ 0x5412;
  function format(n) { return value >> n & 1; }
  for (i = 0; i < 6; i++) { set(8, i, format(i)); }
  set(8, 7, format(6));
  set(8, 8, format(7));
  set(7, 8, format(8));
  for (i = 9; i < 15; i++) { set(14 - i, 8, format(i)); }
  for (i = 0; i < 8; i++) { set(size - 1 - i, 8, format(i)); }
  for (i = 8; i < 15; i++) { set(8, size - 15 + i, format(i)); }
  set(8, size - 8, 1);

  /* ---- the content, in columns of two from the right, up and down ---- */
  at = 0;
  for (i = size - 1; i > 0; i -= 2) {
    if (i === 6) { i = 5; }
    for (j = 0; j < size; j++) {
      for (k = 0; k < 2; k++) {
        x = i - k;
        y = i + 1 & 2 ? j : size - 1 - j;
        if (fixed[y][x]) { continue; }
        value = at < all.length * 8 ? all[at >> 3] >> 7 - (at & 7) & 1 : 0;
        cells[y][x] = value ^ ((x + y) % 2 ? 0 : 1);
        at++;
      }
    }
  }

  /* One path for all dark cells, with the light border that cameras need. */
  for (y = 0; y < size; y++) {
    for (x = 0; x < size; x++) {
      if (!cells[y][x]) { continue; }
      for (k = 1; cells[y][x + k]; k++) { /* as wide as it goes */ }
      path += 'M' + (x + 4) + ' ' + (y + 4) + 'h' + k + 'v1h-' + k + 'z';
      x += k;
    }
  }
  return RF.draw('0 0 ' + (size + 8) + ' ' + (size + 8), 'qr', [['path', { d: path }]]);
};
