import assert from 'node:assert/strict';
import test from 'node:test';
import { clampDominant, dominantFromPixels, tintPalette } from './tint.mjs';

function pixels(...colors) {
  const data = [];
  for (const [r, g, b, n] of colors) for (let i = 0; i < n; i++) data.push(r, g, b, 255);
  return data;
}

test('dominant colour picks the salient bucket', () => {
  const d = dominantFromPixels(pixels([30, 80, 160, 90], [120, 120, 120, 10]));
  assert.ok(d.b > d.r && d.b > 120, JSON.stringify(d));
  assert.equal(dominantFromPixels([]), null);
  assert.equal(dominantFromPixels([10, 20, 30, 0]), null); // transparent only
});

test('clamping keeps bright colours dark-chrome safe', () => {
  const white = clampDominant({ r: 255, g: 255, b: 255 });
  assert.ok(white.r <= 120 && white.g <= 120 && white.b <= 120, JSON.stringify(white));
  const black = clampDominant({ r: 0, g: 0, b: 0 });
  assert.ok(black.r >= 35, JSON.stringify(black));
  const saturated = clampDominant({ r: 255, g: 0, b: 0 });
  assert.ok(saturated.r > saturated.g + 20 && saturated.r <= 180, JSON.stringify(saturated));
});

test('palette tints every anchor toward the dominant colour and stays dark', () => {
  const palette = tintPalette({ r: 40, g: 110, b: 70 });
  for (const key of ['frame', 'canvas', 'control', 'raised', 'edge', 'hover', 'panel']) {
    assert.match(palette[key], /^rgb\(\d+ \d+ \d+\)$/, key);
  }
  const [, g, b] = palette.frame.match(/\d+/g).map(Number);
  assert.ok(g > 34 && g > b, palette.frame); // moved toward green
  assert.equal(tintPalette(null), null);
});
