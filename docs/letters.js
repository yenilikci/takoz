// The takoz typeface. Every letter is a solid block, and wedges driven into it
// make the letter. scripts/font.mjs turns this file into fonts/takoz.woff2.
//
// Units are thousandths of an em, and y grows upwards. A wedge is one of:
//   ['top' | 'bottom' | 'left' | 'right', where, width, depth, lean]
//   ['tl' | 'tr' | 'bl' | 'br', across, along, shelf, drop]  cuts a corner off
//   ['cut', side, x1, y1, ...]                 any other shape from one side, clockwise
//   ['in', x1, y1, x2, y2, x3, y3]              goes in from the front
export const HEIGHT = 700;
const GAP = 21;

const chips = (size, ...corners) => corners.map((corner) => [corner, size, size]);

const LETTERS = {
  A: [520, ['tl', 150, 700], ['tr', 150, 700], ['bottom', 260, 130, 210], ['in', 205, 330, 315, 330, 260, 530]],
  B: [470, ['in', 165, 580, 165, 440, 320, 510], ['in', 165, 270, 165, 120, 320, 195], ['right', 355, 100, 90], ...chips(70, 'tr', 'br')],
  C: [440, ['cut', 'right', 440, 465, 200, 430, 165, 350, 200, 270, 440, 235], ...chips(95, 'tl', 'bl')],
  D: [480, ['in', 170, 545, 170, 155, 325, 350], ['tr', 130, 190], ['br', 130, 190]],
  E: [400, ['right', 485, 100, 235], ['right', 215, 100, 235]],
  F: [400, ['right', 480, 100, 235], ['br', 230, 315, 165]],
  G: [480, ['cut', 'right', 480, 530, 160, 480, 232, 150, 300, 385, 480, 405], ...chips(95, 'tl', 'bl')],
  H: [500, ['cut', 'top', 172, 700, 222, 435, 278, 435, 328, 700], ['cut', 'bottom', 328, 0, 278, 265, 222, 265, 172, 0]],
  I: [175],
  J: [390, ['tl', 215, 440, 160], ...chips(95, 'bl')],
  K: [490, ['top', 235, 115, 245], ['bottom', 235, 115, 245], ['right', 350, 190, 175]],
  L: [370, ['tr', 195, 510, 140]],
  M: [640, ['bottom', 205, 110, 400], ['bottom', 435, 110, 400], ['top', 320, 150, 215]],
  N: [500, ['bottom', 200, 110, 455, -20], ['top', 300, 110, 455, 20]],
  O: [500, ['in', 190, 175, 310, 175, 250, 545], ...chips(110, 'tl', 'tr', 'bl', 'br')],
  P: [450, ['in', 165, 575, 165, 405, 315, 490], ['br', 275, 290, 185], ...chips(75, 'tr')],
  Q: [500, ['in', 190, 235, 310, 235, 250, 560], ['bottom', 385, 95, 165, -50], ...chips(110, 'tl', 'tr', 'bl')],
  R: [470, ['in', 165, 580, 165, 430, 315, 505], ['right', 325, 105, 125], ['bottom', 240, 115, 225], ...chips(75, 'tr')],
  S: [440, ['right', 485, 105, 270, 20], ['left', 215, 105, 270, -20], ...chips(85, 'tl', 'br')],
  T: [450, ['bl', 145, 510, 115], ['br', 145, 510, 115]],
  U: [480, ['top', 240, 130, 505], ...chips(95, 'bl', 'br')],
  V: [510, ['top', 255, 145, 400], ['bl', 175, 560], ['br', 175, 560]],
  W: [680, ['top', 225, 110, 430, 10], ['top', 455, 110, 430, -10], ['bottom', 340, 140, 235], ['bl', 85, 560], ['br', 85, 560]],
  X: [510, ['top', 255, 165, 255], ['bottom', 255, 165, 255], ['left', 350, 210, 125], ['right', 350, 210, 125]],
  Y: [510, ['top', 255, 190, 235], ['bl', 172, 545, 172, 225], ['br', 172, 545, 172, 225]],
  Z: [440, ['left', 465, 110, 285, 40], ['right', 235, 110, 285, -40]],
  0: [460, ['in', 170, 545, 290, 545, 230, 155], ...chips(95, 'tl', 'tr', 'bl', 'br')],
  1: [290, ['tl', 105, 130], ['bl', 120, 430, 95]],
  2: [430, ['left', 480, 110, 270, 30], ['right', 220, 110, 270, -30], ...chips(95, 'tr')],
  3: [430, ['left', 490, 100, 250], ['left', 210, 100, 250], ['right', 350, 100, 80], ...chips(75, 'tr', 'br')],
  4: [470, ['bl', 275, 200, 245], ['top', 215, 125, 320, 10]],
  5: [430, ['right', 490, 105, 265], ['left', 220, 105, 265], ...chips(95, 'br')],
  6: [450, ['right', 490, 105, 285], ['in', 160, 325, 160, 145, 310, 235], ...chips(95, 'tl', 'bl', 'br')],
  7: [420, ['bl', 75, 515, 215], ['br', 165, 700]],
  8: [460, ['in', 160, 590, 300, 590, 230, 430], ['in', 160, 110, 300, 110, 230, 285], ['left', 350, 110, 75], ['right', 350, 110, 75], ...chips(75, 'tl', 'tr', 'bl', 'br')],
  9: [450, ['left', 210, 105, 285], ['in', 290, 555, 290, 375, 140, 465], ...chips(95, 'tl', 'tr', 'br')],
};

// Everything that is not one block of full height: plain polygons.
const SIGNS = {
  ' ': [200],
  '.': [165, [0, 0, 0, 165, 165, 165, 165, 0]],
  ',': [165, [0, -90, 0, 165, 165, 165, 165, 60]],
  ':': [165, [0, 0, 0, 165, 165, 165, 165, 0], [0, 375, 0, 540, 165, 540, 165, 375]],
  ';': [165, [0, -90, 0, 165, 165, 165, 165, 60], [0, 375, 0, 540, 165, 540, 165, 375]],
  '!': [190, [0, 700, 190, 700, 125, 225, 65, 225], [12, 0, 12, 165, 178, 165, 178, 0]],
  '?': [420, [0, 540, 0, 700, 335, 700, 420, 615, 420, 400, 225, 225, 150, 225, 150, 375, 265, 480], [112, 0, 112, 165, 277, 165, 277, 0]],
  '-': [270, [0, 275, 0, 425, 270, 390, 270, 310]],
  '+': [390, [120, 130, 120, 275, 0, 275, 0, 425, 120, 425, 120, 570, 270, 570, 270, 425, 390, 425, 390, 275, 270, 275, 270, 130]],
  '=': [350, [0, 405, 0, 540, 350, 540, 350, 405], [0, 160, 0, 295, 350, 295, 350, 160]],
  '/': [380, [0, -40, 215, 740, 380, 740, 165, -40]],
  '%': [620, [135, 0, 350, 700, 485, 700, 270, 0], [0, 700, 250, 700, 125, 430], [370, 0, 620, 0, 495, 270]],
  "'": [140, [0, 700, 140, 700, 70, 440]],
  '"': [320, [0, 700, 140, 700, 70, 440], [180, 700, 320, 700, 250, 440]],
  '(': [240, [75, -60, 0, 130, 0, 570, 75, 760, 240, 760, 155, 350, 240, -60]],
  ')': [240, [0, -60, 85, 350, 0, 760, 165, 760, 240, 570, 240, 130, 165, -60]],
  '#': [500, [70, 0, 70, 160, 0, 160, 0, 290, 70, 290, 70, 410, 0, 410, 0, 540, 70, 540, 70, 700, 205, 700, 205, 540, 295, 540, 295, 700, 430, 700, 430, 540, 500, 540, 500, 410, 430, 410, 430, 290, 500, 290, 500, 160, 430, 160, 430, 0, 295, 0, 295, 160, 205, 160, 205, 0], [205, 290, 295, 290, 295, 410, 205, 410]],
  '&': [520, [0, 100, 0, 330, 70, 390, 30, 440, 30, 600, 130, 700, 390, 700, 390, 480, 350, 420, 420, 350, 520, 420, 520, 0, 100, 0], [165, 590, 265, 590, 215, 470], [160, 300, 320, 150, 160, 150]],
};

// Turkish letters: small wedges above and below.
const MARKS = {
  Ç: ['C', (x) => [[x - 75, -35, x + 75, -35, x + 20, -190]]],
  Ş: ['S', (x) => [[x - 75, -35, x + 75, -35, x + 20, -190]]],
  Ğ: ['G', (x) => [[x - 110, 890, x + 110, 890, x, 745]]],
  İ: ['I', (x) => [[x - 75, 890, x + 75, 890, x, 745]]],
  Ö: ['O', (x) => [[x - 150, 890, x - 20, 890, x - 85, 745], [x + 20, 890, x + 150, 890, x + 85, 745]]],
  Ü: ['U', (x) => [[x - 150, 890, x - 20, 890, x - 85, 745], [x + 20, 890, x + 150, 890, x + 85, 745]]],
};

// Slanted sides leave a hole between letters. These pairs move closer.
const PAIRS = {
  AT: -45, TA: -45, AV: -70, VA: -70, AW: -35, WA: -35, AY: -65, YA: -60, LT: -60, LV: -60, LY: -65,
  PA: -50, FA: -40, TJ: -40, FJ: -30, 'T.': -70, 'F.': -60, 'P.': -60, 'V.': -75, 'Y.': -75, 'T,': -70, 'P,': -60, 'Y,': -75,
  KO: -15, OT: -15, TO: -15, '7.': -60, 'L?': -40, AO: -15, OA: -15, '74': -30,
};

const turn = (points) => {
  let area = 0;
  for (let i = 0; i < points.length; i += 1) {
    const [x1, y1] = points[i];
    const [x2, y2] = points[(i + 1) % points.length];
    area += x1 * y2 - x2 * y1;
  }
  return area;
};
const clockwise = (points) => (turn(points) < 0 ? points : [...points].reverse());
const pairs = (flat) => Array.from({ length: flat.length / 2 }, (_, i) => [flat[2 * i], flat[2 * i + 1]]);

const FROM = { top: [0, 1], bottom: [0, -1], left: [-1, 0], right: [1, 0] };

// The triangle of a wedge, and the way it goes in.
function triangle([side, a, b, depth, lean = 0], width) {
  const shelf = depth ? [[depth, b - lean]] : [];
  const half = b / 2;
  switch (side) {
    case 'top': return { points: [[a - half, HEIGHT], [a + half, HEIGHT], [a + lean, HEIGHT - depth]], from: FROM.top };
    case 'bottom': return { points: [[a + half, 0], [a - half, 0], [a + lean, depth]], from: FROM.bottom };
    case 'left': return { points: [[0, a - half], [0, a + half], [depth, a + lean]], from: FROM.left };
    case 'right': return { points: [[width, a + half], [width, a - half], [width - depth, a + lean]], from: FROM.right };
    case 'tl': return { points: [[0, HEIGHT - b], [0, HEIGHT], [a, HEIGHT], ...shelf.map(([x, y]) => [x, HEIGHT - y])], from: FROM.left };
    case 'tr': return { points: [[width - a, HEIGHT], [width, HEIGHT], [width, HEIGHT - b], ...shelf.map(([x, y]) => [width - x, HEIGHT - y])], from: FROM.right };
    case 'br': return { points: [[width, b], [width, 0], [width - a, 0], ...shelf.map(([x, y]) => [width - x, y])], from: FROM.right };
    case 'bl': return { points: [[a, 0], [0, 0], [0, b], ...shelf], from: FROM.left };
    default: throw new Error(`No such side: ${side}`);
  }
}

function block([width, ...cuts]) {
  const inside = cuts.filter(([side]) => side === 'in').map(([, ...flat]) => ({ points: clockwise(pairs(flat)), from: [0, 0] }));
  const sides = { left: [], top: [], right: [], bottom: [] };
  const corners = { bl: [[0, 0]], tl: [[0, HEIGHT]], tr: [[width, HEIGHT]], br: [[width, 0]] };
  const outside = cuts.filter(([side]) => side !== 'in').map((cut) => {
    if (cut[0] === 'cut') {
      const points = pairs(cut.slice(2));
      sides[cut[1]].push(points);
      return { points, from: FROM[cut[1]] };
    }
    const wedge = triangle(cut, width);
    const [first, second, third] = wedge.points;
    if (cut[0] in sides) sides[cut[0]].push([first, third, second]);
    // Around the corner, past the shelf if there is one.
    else corners[cut[0]] = wedge.points.length === 4 ? [first, wedge.points[3], third] : [first, third];
    return wedge;
  });
  sides.left.sort((a, b) => a[0][1] - b[0][1]);
  sides.top.sort((a, b) => a[0][0] - b[0][0]);
  sides.right.sort((a, b) => b[0][1] - a[0][1]);
  sides.bottom.sort((a, b) => b[0][0] - a[0][0]);
  // A corner that is cut to the end of a side would leave the same point twice.
  const outline = [corners.bl, ...sides.left, corners.tl, ...sides.top, corners.tr, ...sides.right, corners.br, ...sides.bottom].flat()
    .filter(([x, y], i, all) => { const [u, v] = all.at(i - 1); return x !== u || y !== v; });
  return {
    width,
    contours: [outline, ...inside.map(({ points }) => [...points].reverse())],
    wedges: [...outside, ...inside],
    body: [[0, 0], [0, HEIGHT], [width, HEIGHT], [width, 0]],
  };
}

const cache = new Map();

// One glyph: its outline, and for a letter also the block and the wedges in it.
export function glyph(character) {
  const key = character === 'i' ? 'I' : character.toLocaleUpperCase('tr').replace('İ', character === 'İ' ? 'İ' : 'I');
  if (!cache.has(key)) cache.set(key, draw(key));
  return cache.get(key);
}

function draw(key) {
  if (key in LETTERS) return block(LETTERS[key]);
  if (key in MARKS) {
    const [base, marks] = MARKS[key];
    const letter = block(LETTERS[base]);
    const added = marks(letter.width / 2).map((flat) => clockwise(pairs(flat)));
    return { ...letter, contours: [...letter.contours, ...added], marks: added };
  }
  if (key in SIGNS) {
    const [width, ...polygons] = SIGNS[key];
    const [first, ...rest] = polygons.map((flat) => clockwise(pairs(flat)));
    const holes = key === '#' || key === '&';
    return { width, contours: first ? [first, ...rest.map((points) => (holes ? [...points].reverse() : points))] : [], wedges: [] };
  }
  return null;
}

export const characters = [...Object.keys(LETTERS), ...Object.keys(MARKS), ...Object.keys(SIGNS)];
export const pairsOf = PAIRS;
export const gap = GAP;

// Places the glyphs of a text next to each other, as the font does.
export function layOut(text) {
  let x = 0;
  let before = '';
  const glyphs = [];
  for (const character of text) {
    const found = glyph(character);
    if (!found) continue;
    const key = character.toUpperCase();
    x += PAIRS[before + key] ?? 0;
    glyphs.push({ ...found, character, x: x + GAP });
    x += found.width + 2 * GAP;
    before = key;
  }
  return { glyphs, width: x };
}

export const toPath = (contours) => contours.map((points) => `M${points.map(([x, y]) => `${x} ${HEIGHT - y}`).join('L')}z`).join('');
