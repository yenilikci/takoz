import { HEIGHT, layOut, toPath } from './letters.js';

const $ = (selector) => document.querySelector(selector);
const calm = matchMedia('(prefers-reduced-motion: reduce)');

// Draws a word as blocks, and drives the wedges in. `color` paints the wedges;
// without it they are only holes.
function drive(word, { color = '', delay = 0 } = {}) {
  const { glyphs, width } = layOut(word);
  const id = `w${Math.random().toString(36).slice(2)}`;
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', `0 0 ${width} ${HEIGHT}`);
  svg.setAttribute('aria-hidden', 'true');
  svg.innerHTML = glyphs.map((glyph, i) => {
    const letter = `<path fill="currentColor" d="${toPath(glyph.contours)}"/>`;
    const wedges = glyph.wedges.map(({ points }) => `<path fill="${color || 'currentColor'}" d="${toPath([points])}"/>`).join('');
    return `<g transform="translate(${glyph.x})">${color ? wedges : ''}<g class="done">${letter}</g><clipPath id="${id}${i}"><path d="M0-400h${glyph.width}v1500h-${glyph.width}z"/></clipPath></g>`;
  }).join('');
  if (!calm.matches) glyphs.forEach((glyph, i) => hammer(svg.children[i], glyph, `${id}${i}`, color, delay + i * 55));
  return svg;
}

function hammer(group, glyph, clip, color, delay) {
  if (!glyph.wedges.length) return;
  const done = [...group.children].filter((child) => child.tagName !== 'clipPath');
  for (const child of done) child.style.visibility = 'hidden';
  const work = document.createElementNS('http://www.w3.org/2000/svg', 'g');
  const ground = color || 'var(--ground)';
  work.innerHTML = `<path fill="currentColor" d="${toPath([glyph.body, ...(glyph.marks ?? [])])}"/><g clip-path="url(#${clip})">${glyph.wedges.map(({ points }) => `<path fill="${ground}" stroke="${ground}" stroke-width="3" d="${toPath([points])}"/>`).join('')}</g>`;
  group.append(work);
  const moves = [...work.lastChild.children].map((path, i) => {
    const { from: [x, y] } = glyph.wedges[i];
    const inFront = x === 0 && y === 0;
    path.style.transformBox = 'fill-box';
    path.style.transformOrigin = 'center';
    const at = (far) => (inFront ? { transform: `scale(${1 - far})` } : { transform: `translate(${x * far * 420}px, ${-y * far * 420}px)` });
    // Two blows: the first drives the wedge half in.
    return path.animate([
      { ...at(1), easing: 'cubic-bezier(.6, 0, 1, .6)' },
      { ...at(0.42), offset: 0.38 },
      { ...at(0.42), offset: 0.58, easing: 'cubic-bezier(.6, 0, 1, .6)' },
      { ...at(0), offset: 1 },
    ], { duration: 430, delay: delay + i * 110, fill: 'both' }).finished;
  });
  Promise.all(moves).then(() => {
    work.remove();
    for (const child of done) child.style.visibility = '';
  }, () => {});
}

const title = $('#title');
const text = title.textContent.trim();
let order = 0;
title.replaceChildren(
  Object.assign(document.createElement('span'), { className: 'text', textContent: text }),
  ...['Working', 'or waiting?'].map((words) => {
    const line = Object.assign(document.createElement('span'), { className: 'line' });
    for (const word of words.split(' ')) {
      line.append(drive(word, { color: word === 'waiting?' ? 'var(--wedge)' : '', delay: 150 + order * 55 }));
      order += word.length;
    }
    return line;
  }),
);

for (const button of document.querySelectorAll('[data-copy]')) {
  button.hidden = false;
  button.addEventListener('click', async () => {
    const copied = await navigator.clipboard.writeText(button.dataset.copy).then(() => true, () => false);
    button.textContent = copied ? 'Copied' : 'Press Ctrl+C';
    if (!copied) getSelection().selectAllChildren(button.previousElementSibling);
    setTimeout(() => { button.textContent = 'Copy'; }, 1800);
  });
}

// Runs `step` with the seconds since the last frame while `element` is on screen.
function whileSeen(element, step) {
  let frame = 0;
  let last = 0;
  const tick = (now) => {
    step(Math.min((now - last) / 1000, 0.1));
    last = now;
    frame = requestAnimationFrame(tick);
  };
  new IntersectionObserver(([{ isIntersecting }]) => {
    cancelAnimationFrame(frame);
    if (isIntersecting) { last = performance.now(); frame = requestAnimationFrame(tick); }
  }).observe(element);
}

// The wheel on the hill. It is measured as takoz measures a scope.
const WEDGES = [['I/O', 'I/O'], ['sleep', 'sleep'], ['lock', 'other thread'], ['async', 'async']];
const wheel = $('#hero-wheel');
const chock = $('#chock');
const pull = $('#pull');
const hero = { turning: !calm.matches, angle: 0, speed: 3.4, rock: 0, since: 0, cpu: 0, total: 0, waits: {}, wedge: 0, shown: -1 };

function setTurning(turning) {
  hero.turning = turning;
  hero.since = 0;
  if (!turning) hero.rock = hero.speed * 0.05;
  chock.classList.toggle('out', turning);
  pull.textContent = turning ? 'Put a wedge in' : 'Pull the wedge';
  const [name] = WEDGES[hero.wedge];
  $('#chock-name').textContent = name;
  chock.classList.toggle('long', name.length > 4);
}

pull.addEventListener('click', () => {
  if (hero.turning) hero.wedge = (hero.wedge + 1) % WEDGES.length;
  setTurning(!hero.turning);
});
chock.addEventListener('click', () => pull.click());
$('#try').hidden = false;
// The wheel rolls in and meets the first wedge.
if (!calm.matches) {
  chock.classList.add('out');
  pull.textContent = 'Put a wedge in';
  setTimeout(() => { if (hero.turning && hero.wedge === 0) setTurning(false); }, 1500);
}

const verdict = ({ cpu, total, waits }) => {
  const share = cpu / total;
  if (share >= 0.8) return 'CPU-bound';
  const [reason] = Object.entries(waits).sort(([, a], [, b]) => b - a)[0] ?? [WEDGES[0][1]];
  return `${share <= 0.2 ? 'waiting' : 'mixed'}: ${reason}`;
};

whileSeen($('.hero'), (time) => {
  hero.total += time;
  hero.since += time;
  if (hero.turning) {
    hero.cpu += time;
    hero.speed = Math.min(hero.speed + 2.6 * time, 3.6);
  } else {
    const reason = WEDGES[hero.wedge][1];
    hero.waits[reason] = (hero.waits[reason] ?? 0) + time;
    hero.speed *= Math.exp(-16 * time);
  }
  hero.angle += hero.speed * time;
  const rock = hero.turning ? 0 : hero.rock * Math.sin(15 * hero.since) * Math.exp(-5 * hero.since);
  if (!calm.matches) {
    const radius = wheel.clientWidth / 2;
    wheel.style.transform = `translateX(${-rock * radius}px) rotate(${hero.angle - rock}rad)`;
    $('#marks').style.backgroundPositionX = `${-hero.angle * radius}px`;
  }
  const tenth = Math.floor(hero.total * 10);
  if (tenth === hero.shown) return;
  hero.shown = tenth;
  const share = Math.round((100 * hero.cpu) / hero.total);
  $('#live-total').textContent = `${hero.total.toFixed(1)}s`;
  $('#live-cpu').textContent = `${share}%`;
  $('#live-wait').textContent = `${100 - share}%`;
  $('#live-verdict').textContent = verdict(hero);
});

// Two wheels and one clock.
const works = $('.works .wheel');
const road = $('.works .flat');
let clock = 0;
let turned = 0;
whileSeen($('.pair'), (time) => {
  clock += time;
  turned += 3.2 * time;
  if (!calm.matches) works.style.transform = `rotate(${turned}rad)`;
  for (const face of document.querySelectorAll('[data-clock]')) face.textContent = `${clock.toFixed(1)}s`;
  if (!calm.matches) {
    const shift = -(turned * works.clientWidth) / 2 % 80;
    road.style.borderImageSource = `repeating-linear-gradient(90deg, var(--ink) ${shift - 80}px ${shift - 16}px, transparent ${shift - 16}px ${shift}px)`;
  }
});

// The report: a bar for each scope, and how to read it.
const READINGS = {
  resize: 'works nearly all of the time. Give it less to do: this is the one place where faster code helps.',
  download: 'sits and waits for the network. Faster code changes nothing here. Fetch more photos at once, or smaller ones.',
  save: 'mostly waits for another thread. All four threads want the same lock, so hold it for less time.',
  thumbnail: 'does next to nothing itself. Its time is in the three functions it calls, so look at those.',
};
const table = $('#rows');
const rows = [...table.tBodies[0].rows];
const longest = Math.max(...rows.map(({ dataset }) => Number(dataset.cpu) + Number(dataset.wait)));
for (const row of rows) {
  const { cpu, wait } = row.dataset;
  const bar = document.createElement('tr');
  bar.className = 'bar';
  bar.setAttribute('aria-hidden', 'true');
  bar.innerHTML = `<td colspan="6"><div class="share"><i style="width: ${(100 * cpu) / longest}%"></i><i style="width: ${(100 * wait) / longest}%"></i></div></td>`;
  row.after(bar);
  row.addEventListener('click', () => pick(row));
}
function pick(picked) {
  for (const row of rows) {
    row.classList.toggle('picked', row === picked);
    row.querySelector('button').setAttribute('aria-pressed', String(row === picked));
  }
  const name = picked.querySelector('button').textContent;
  $('#reading').replaceChildren(Object.assign(document.createElement('strong'), { textContent: name }), ` ${READINGS[name]}`);
}
pick(rows[0]);

// Six tasks on one thread. One of them sleeps when it gets to the middle.
const COUNT = 6;
const lane = $('#lane');
lane.innerHTML = `<div class="bay"></div>${'<svg class="wheel"><use href="#wheel"/></svg>'.repeat(COUNT)}<svg class="still off" viewBox="0 0 160 120"><path d="M0 120 152 0h8v120z"/></svg>`;
const wheels = [...lane.querySelectorAll('.wheel')];
const bay = lane.querySelector('.bay');
const still = lane.querySelector('.still');
const convoy = { mode: 'blocks', moved: 0, held: 0, parked: false, height: 0, past: false };

whileSeen(lane, (time) => {
  const size = Math.min(Math.max(lane.clientWidth * 0.1, 62), 128);
  lane.style.setProperty('--size', `${size}px`);
  const loop = Math.max(lane.clientWidth + size * 1.5, size * COUNT * 1.25);
  const middle = lane.clientWidth / 2;
  const step = loop / COUNT;
  const yields = convoy.mode === 'yields';
  if (calm.matches) Object.assign(convoy, { moved: middle + size * 0.75, held: yields ? 0 : 1, parked: yields, height: yields ? 1 : 0, past: true });
  else if (convoy.held > 0) convoy.held -= time;
  else convoy.moved += time * loop * 0.13;
  // The first wheel is the one that sleeps.
  const place = (i) => (((convoy.moved + i * step) % loop) + loop) % loop - size * 0.75;
  const reached = place(0) >= middle;
  if (reached && !convoy.past) {
    if (convoy.mode === 'blocks' && !convoy.parked) convoy.held = 1.9;
    else convoy.parked = !convoy.parked;
  }
  convoy.past = reached;
  const lift = convoy.parked ? 1 : 0;
  convoy.height += (lift - convoy.height) * Math.min(1, time * 7);
  const up = lane.clientHeight * 0.5;
  wheels.forEach((element, i) => {
    const parked = i === 0 && (convoy.parked || convoy.height > 0.02);
    const x = parked ? middle + (convoy.parked ? 0 : place(0) - middle) : place(i);
    const y = i === 0 ? convoy.height * (up + 8) : 0;
    const roll = i === 0 && convoy.parked ? 0 : (convoy.moved + i * step) / (size / 2);
    element.style.transform = `translate(${x - size / 2}px, ${-y}px) rotate(${roll}rad)`;
  });
  still.classList.toggle('off', convoy.held <= 0);
  still.style.transform = `translateX(${middle + size * 0.172}px)`;
  bay.style.opacity = yields || convoy.parked ? 1 : 0;
});

const LINES = {
  blocks: 'waiting: sleep, blocks the runtime for 100.6ms',
  yields: 'waiting: async',
};
$('#switch').hidden = false;
$('#switch').addEventListener('click', ({ target }) => {
  const { mode } = target.dataset;
  if (!mode) return;
  convoy.mode = mode;
  convoy.held = 0;
  for (const button of $('#switch').children) button.setAttribute('aria-pressed', String(button === target));
  $('#line code').textContent = LINES[mode];
  lane.setAttribute('aria-label', mode === 'blocks'
    ? 'Six wheels share one road. When one of them sleeps on the road, all of them stop.'
    : 'Six wheels share one road. The one that sleeps waits beside the road, and the others roll on.');
});

// The typeface.
const words = $('#words');
const letters = $('#letters');
const show = () => {
  const word = words.value.trim() || 'takoz';
  const svg = drive(word);
  const label = Object.assign(document.createElement('span'), { className: 'text', textContent: word });
  letters.replaceChildren(label, svg);
};
$('#specimen').hidden = false;
$('#specimen').addEventListener('submit', (event) => event.preventDefault());
words.addEventListener('input', show);
new IntersectionObserver(([{ isIntersecting }], observer) => {
  if (isIntersecting) { show(); observer.disconnect(); }
}, { threshold: 0.6 }).observe(letters);
