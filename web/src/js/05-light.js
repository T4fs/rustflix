/* The light in the room: a page glows in the colours of the title it shows, and the controls take on that colour. */

/* The same picture in another width. The server knows 64 (a blurred wash of colour), 160, 360, 480, 640 and 1280. */
RF.sized = function (url, width) {
  if (!url) { return ''; }
  if (/[?&]w=\d+/.test(url)) { return url.replace(/([?&]w=)\d+/, '$1' + width); }
  return url + (url.indexOf('?') < 0 ? '?' : '&') + 'w=' + width;
};

/* The strongest hue of a picture (0-360), or null when it is close to black and white. */
RF.hueOf = function (img) {
  var size = 16, bins = [], sum = 0, best = 0, canvas = document.createElement('canvas'), i, px, max, min, hue;
  canvas.width = size;
  canvas.height = size;
  try {
    px = canvas.getContext('2d');
    px.drawImage(img, 0, 0, size, size);
    px = px.getImageData(0, 0, size, size).data;
  } catch (e) {
    return null;
  }
  for (i = 0; i < 24; i++) { bins.push(0); }
  for (i = 0; i < px.length; i += 4) {
    max = Math.max(px[i], px[i + 1], px[i + 2]);
    min = Math.min(px[i], px[i + 1], px[i + 2]);
    if (max === min) { continue; }
    if (max === px[i]) { hue = ((px[i + 1] - px[i + 2]) / (max - min) + 6) % 6; }
    else if (max === px[i + 1]) { hue = (px[i + 2] - px[i]) / (max - min) + 2; }
    else { hue = (px[i] - px[i + 1]) / (max - min) + 4; }
    bins[Math.floor(hue * 4) % 24] += (max - min) * (max - min);
    sum += (max - min) / 255;
  }
  if (sum / (size * size) < 0.06) { return null; }
  /* Skin and wood would turn half of all covers orange, so the other colours get a head start. */
  bins[1] *= 0.3;
  bins[2] *= 0.3;
  for (i = 1; i < 24; i++) { if (bins[i] > bins[best]) { best = i; } }
  /* What is still orange becomes gold, and tomato becomes rose. */
  return best === 0 ? 350 : best < 3 ? 46 : best * 15 + 7.5;
};

/* A bright, clear tone of a hue as "r, g, b", always light enough to read on black. */
RF.tone = function (hue) {
  var light = 0.53, rgb, shine;
  function part(n) {
    var k = (n + (hue + 360) % 360 / 30) % 12;
    return Math.round(255 * (light - 0.72 * Math.min(light, 1 - light) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  }
  do {
    light += 0.03;
    rgb = [part(0), part(8), part(4)];
    shine = 0.2126 * Math.pow(rgb[0] / 255, 2.2) + 0.7152 * Math.pow(rgb[1] / 255, 2.2) + 0.0722 * Math.pow(rgb[2] / 255, 2.2);
  } while (shine < 0.24 && light < 0.86);
  return rgb.join(', ');
};

/* Sets the two accent colours. Without a hue, the ones from the stylesheet return. */
RF.accent = function (hue) {
  var style = document.documentElement.style, second;
  if (hue === null) {
    style.removeProperty('--glow');
    style.removeProperty('--glow2');
    return;
  }
  /* A neighbour on the colour wheel, on the side away from orange. */
  second = hue > 300 ? hue - 44 : hue < 90 ? hue + 14 : hue + 40;
  style.setProperty('--glow', RF.tone(hue));
  style.setProperty('--glow2', RF.tone(second));
};

/* Lights the page with a picture; '' turns it back to the plain default. `scene` is an optional wide picture that is
   shown sharp on top of the wash. */
RF.light = function (url, scene) {
  var wash = document.getElementById('wash'), img;
  function put(address, name) {
    var layer = RF.el('i' + name);
    layer.style.backgroundImage = 'url("' + address + '")';
    wash.appendChild(layer);
    /* Measuring makes the browser draw the invisible state first, so the layer fades in. */
    layer.getBoundingClientRect();
    layer.className += ' on';
    return layer;
  }
  function sweep(keep) {
    var old = [], i;
    for (i = 0; i < wash.childNodes.length; i++) { if (keep.indexOf(wash.childNodes[i]) < 0) { old.push(wash.childNodes[i]); } }
    setTimeout(function () {
      for (i = 0; i < old.length; i++) { if (old[i].parentNode) { wash.removeChild(old[i]); } }
    }, 1200);
    return old;
  }
  if (url === RF.lit) { return; }
  RF.lit = url;
  if (!url) {
    sweep([]).forEach(function (layer) { layer.className = layer.className.replace(' on', ''); });
    RF.accent(null);
    return;
  }
  img = new Image();
  img.onload = function () {
    var layer, wide;
    if (RF.lit !== url) { return; }
    layer = put(img.src, '');
    sweep([layer]);
    RF.accent(RF.hueOf(img));
    if (!scene) { return; }
    wide = new Image();
    wide.onload = function () {
      /* Many sites hand out the small cover as their wide picture; stretched over the page it would only be a blur. */
      if (RF.lit === url && wide.naturalWidth >= 700 && wide.naturalWidth > wide.naturalHeight * 1.2) { put(wide.src, '.sharp'); }
    };
    wide.src = scene;
  };
  img.src = RF.sized(url, 64);
};
