// Writes docs/fonts/takoz.woff2 from docs/letters.js. Run: node scripts/font.mjs
import { brotliCompressSync } from 'node:zlib';
import { writeFileSync } from 'node:fs';
import { HEIGHT, characters, gap, glyph, pairsOf } from '../docs/letters.js';

const EM = 1000;
const ASCENT = 900;
const DESCENT = 200;

class Writer {
  bytes = [];
  u8(...values) { for (const v of values) this.bytes.push(v & 255); return this; }
  u16(...values) { for (const v of values) this.u8(v >> 8, v); return this; }
  u32(...values) { for (const v of values) this.u8(v >>> 24, v >>> 16, v >>> 8, v); return this; }
  text(value) { return this.u8(...Buffer.from(value, 'latin1')); }
  add(bytes) { for (const b of bytes) this.bytes.push(b); return this; }
  pad() { while (this.bytes.length % 4) this.bytes.push(0); return this; }
  get length() { return this.bytes.length; }
}

const missing = { width: 400, contours: [[[0, 0], [0, HEIGHT], [400, HEIGHT], [400, 0]]] };
const glyphs = [missing, ...characters.map(glyph)];
const indexOf = new Map(characters.map((character, i) => [character, i + 1]));

const codes = new Map();
for (const [character, index] of indexOf) {
  codes.set(character.codePointAt(0), index);
  const small = character === 'I' ? ['i', 'ı'] : character === 'İ' ? [] : [character.toLowerCase()];
  for (const other of small) codes.set(other.codePointAt(0), index);
}
codes.set(0xa0, indexOf.get(' '));
codes.set(0x2019, indexOf.get("'"));
const mapped = [...codes].sort(([a], [b]) => a - b);

const box = (points) => {
  const xs = points.map(([x]) => x);
  const ys = points.map(([, y]) => y);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
};

const glyf = new Writer();
const loca = [0];
const boxes = glyphs.map(({ contours }) => {
  const placed = contours.map((points) => points.map(([x, y]) => [Math.round(x + gap), Math.round(y)]));
  const points = placed.flat();
  const bounds = points.length ? box(points) : [0, 0, 0, 0];
  if (points.length) {
    glyf.u16(placed.length, ...bounds);
    let end = -1;
    for (const contour of placed) glyf.u16(end += contour.length);
    glyf.u16(0);
    for (const _ of points) glyf.u8(1);
    for (const axis of [0, 1]) {
      let before = 0;
      for (const point of points) { glyf.u16(point[axis] - before); before = point[axis]; }
    }
    glyf.pad();
  }
  loca.push(glyf.length);
  return bounds;
});
const advances = glyphs.map(({ width }) => width + 2 * gap);
const all = box(boxes.flatMap(([a, b, c, d]) => [[a, b], [c, d]]));

const head = (sum) => new Writer().u32(0x10000, 0x10000, sum, 0x5f0f3cf5).u16(0x000b, EM).u32(0, 0, 0, 0).u16(...all, 0, 8, 2, 1, 0);
const hhea = new Writer().u32(0x10000).u16(ASCENT, -DESCENT, 0, Math.max(...advances), 0, 0, all[2], 1, 0, 0, 0, 0, 0, 0, 0, glyphs.length);
const counts = glyphs.map(({ contours }) => [contours.flat().length, contours.length]);
const maxp = new Writer().u32(0x10000).u16(glyphs.length, Math.max(...counts.map(([p]) => p)), Math.max(...counts.map(([, c]) => c)), 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0);
const hmtx = new Writer();
glyphs.forEach((_, i) => hmtx.u16(advances[i], boxes[i][0]));

// Character map, format 4: one segment for each run with the same distance.
const runs = [];
for (const [code, index] of mapped) {
  const last = runs.at(-1);
  if (last && code === last.end + 1 && index - code === last.delta) last.end = code;
  else runs.push({ start: code, end: code, delta: index - code });
}
runs.push({ start: 0xffff, end: 0xffff, delta: 1 });
const power = Math.floor(Math.log2(runs.length));
const cmap = new Writer().u16(0, 1, 3, 1).u32(12).u16(4, 16 + 8 * runs.length, 0, 2 * runs.length, 2 ** (power + 1), power, 2 * runs.length - 2 ** (power + 1));
cmap.u16(...runs.map(({ end }) => end), 0, ...runs.map(({ start }) => start), ...runs.map(({ delta }) => delta), ...runs.map(() => 0));

const kerned = Object.entries(pairsOf).map(([[a, b], value]) => [indexOf.get(a), indexOf.get(b), value]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
const step = Math.floor(Math.log2(kerned.length));
const kern = new Writer().u16(0, 1, 0, 14 + 6 * kerned.length, 1, kerned.length, 6 * 2 ** step, step, 6 * (kerned.length - 2 ** step));
for (const pair of kerned) kern.u16(...pair);

const names = [[0, 'Copyright 2027 The takoz authors'], [1, 'Takoz'], [2, 'Regular'], [3, 'takoz 1.0'], [4, 'Takoz'], [5, 'Version 1.0'], [6, 'Takoz-Regular'], [13, 'MIT OR Apache-2.0']];
const name = new Writer().u16(0, names.length, 6 + 12 * names.length);
const strings = new Writer();
for (const [id, value] of names) {
  name.u16(3, 1, 0x409, id, 2 * value.length, strings.length);
  for (const character of value) strings.u16(character.charCodeAt(0));
}
name.add(strings.bytes);

const os2 = new Writer().u16(4, Math.round(advances.reduce((a, b) => a + b) / advances.length), 900, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0)
  .u8(...Array(10).fill(0)).u32(0, 0, 0, 0).text('TAKZ').u16(0x40, mapped[0][0], mapped.at(-1)[0], ASCENT, -DESCENT, 0, ASCENT, DESCENT)
  .u32(1, 0).u16(HEIGHT, HEIGHT, 0, 32, 2);
const post = new Writer().u32(0x30000, 0).u16(-100, 50).u32(0, 0, 0, 0, 0);

const build = (headTable) => ({ 'OS/2': os2, cmap, glyf, head: headTable, hhea, hmtx, kern, loca: new Writer().u32(...loca), maxp, name, post });
const sumOf = (bytes) => {
  let sum = 0;
  for (let i = 0; i < bytes.length; i += 4) sum = (sum + (((bytes[i] << 24) | ((bytes[i + 1] ?? 0) << 16) | ((bytes[i + 2] ?? 0) << 8) | (bytes[i + 3] ?? 0)) >>> 0)) >>> 0;
  return sum;
};
function sfnt(tables) {
  const list = Object.entries(tables);
  const exponent = Math.floor(Math.log2(list.length));
  const file = new Writer().u32(0x10000).u16(list.length, 16 * 2 ** exponent, exponent, 16 * (list.length - 2 ** exponent));
  let offset = 12 + 16 * list.length;
  for (const [tag, { bytes }] of list) {
    file.text(tag).u32(sumOf(bytes), offset, bytes.length);
    offset += Math.ceil(bytes.length / 4) * 4;
  }
  for (const [, { bytes }] of list) file.add(bytes).pad();
  return file.bytes;
}
const tables = build(head((0xb1b0afba - sumOf(sfnt(build(head(0))))) >>> 0));

// WOFF2 without its optional transforms: version 3 means "as it is" for glyf and loca.
const TAGS = ['cmap', 'head', 'hhea', 'hmtx', 'maxp', 'name', 'OS/2', 'post', 'cvt ', 'fpgm', 'glyf', 'loca', 'prep', 'CFF ', 'VORG', 'EBDT', 'EBLC', 'gasp', 'hdmx', 'kern'];
const base128 = (value) => {
  const out = [value & 127];
  for (let rest = value >>> 7; rest; rest >>>= 7) out.unshift((rest & 127) | 128);
  return out;
};
const directory = new Writer();
const data = new Writer();
for (const [tag, { bytes }] of Object.entries(tables)) {
  const asIs = tag === 'glyf' || tag === 'loca' ? 3 : 0;
  directory.u8((asIs << 6) | TAGS.indexOf(tag), ...base128(bytes.length));
  data.add(bytes);
}
const packed = brotliCompressSync(Buffer.from(data.bytes));
const total = Math.ceil((48 + directory.length + packed.length) / 4) * 4;
const file = new Writer().text('wOF2').u32(0x10000, total).u16(Object.keys(tables).length, 0).u32(sfnt(tables).length, packed.length).u16(1, 0).u32(0, 0, 0, 0, 0)
  .add(directory.bytes).add(packed).pad();
writeFileSync(new URL('../docs/fonts/takoz.woff2', import.meta.url), Buffer.from(file.bytes));
console.log(`docs/fonts/takoz.woff2: ${glyphs.length} glyphs, ${file.length} bytes`);
