// Derive a dark chrome palette from a background image's dominant colour.

function rgbToHsl(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h;
  if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return [h * 60, s, l];
}

function hslToRgb(h, s, l) {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let r = 0, g = 0, b = 0;
  if (h < 60) { r = c; g = x; }
  else if (h < 120) { r = x; g = c; }
  else if (h < 180) { g = c; b = x; }
  else if (h < 240) { g = x; b = c; }
  else if (h < 300) { r = x; b = c; }
  else { r = c; b = x; }
  return {
    r: Math.round((r + m) * 255),
    g: Math.round((g + m) * 255),
    b: Math.round((b + m) * 255),
  };
}

// Saturation weighted so a vivid minority colour beats a grey majority,
// while a plain photo still resolves to its most common salient bucket.
export function dominantFromPixels(data) {
  const buckets = new Map();
  if (!data || data.length < 4) return null;
  for (let i = 0; i + 3 < data.length; i += 4) {
    if (data[i + 3] < 128) continue;
    const r = data[i], g = data[i + 1], b = data[i + 2];
    const key = ((r >> 5) << 6) | ((g >> 5) << 3) | (b >> 5);
    let bucket = buckets.get(key);
    if (!bucket) {
      bucket = { count: 0, r: 0, g: 0, b: 0, sat: 0 };
      buckets.set(key, bucket);
    }
    bucket.count += 1;
    bucket.r += r; bucket.g += g; bucket.b += b;
    bucket.sat += rgbToHsl(r, g, b)[1];
  }
  let best = null, bestScore = -1;
  for (const bucket of buckets.values()) {
    const avgSat = bucket.sat / bucket.count;
    const score = bucket.count * (0.35 + avgSat);
    if (score > bestScore) { bestScore = score; best = bucket; }
  }
  if (!best) return null;
  return {
    r: Math.round(best.r / best.count),
    g: Math.round(best.g / best.count),
    b: Math.round(best.b / best.count),
  };
}

// Keep the hue but stay inside the range where a dark palette keeps light
// text readable.
export function clampDominant({ r, g, b }) {
  const [h, s, l] = rgbToHsl(r, g, b);
  return hslToRgb(h, Math.min(s, 0.55), Math.min(0.42, Math.max(0.18, l)));
}

function mix([ar, ag, ab], { r, g, b }, amount) {
  const channel = (a, c) => Math.round(a + (c - a) * amount);
  return `rgb(${channel(ar, r)} ${channel(ag, g)} ${channel(ab, b)})`;
}

// Drift's charcoal anchors, tinted toward the (clamped) dominant colour.
const anchors = {
  frame: [[32, 34, 37], 0.30],
  canvas: [[23, 25, 27], 0.22],
  control: [[40, 42, 46], 0.26],
  raised: [[52, 55, 59], 0.26],
  edge: [[58, 61, 66], 0.24],
  hover: [[41, 44, 48], 0.26],
  panel: [[34, 36, 39], 0.28],
};

export function tintPalette(dominant) {
  if (!dominant) return null;
  const colour = clampDominant(dominant);
  return Object.fromEntries(
    Object.entries(anchors).map(([name, [anchor, amount]]) => [name, mix(anchor, colour, amount)]),
  );
}
