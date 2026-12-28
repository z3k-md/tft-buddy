const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const wait = (ms) => new Promise((done) => setTimeout(done, ms));

// The header takes over the download once the hero's button is behind it.
const header = document.querySelector('.top');
new IntersectionObserver(([hero]) => header.classList.toggle('scrolled', !hero.isIntersecting), {
  rootMargin: `-${header.offsetHeight}px 0px 0px`,
}).observe(document.querySelector('.hero .get'));

// The comparison: press or drag anywhere on the picture, or use the arrow keys.
const compare = document.querySelector('.compare');
const range = compare.querySelector('input');
let touched = false;

function show(at) {
  compare.style.setProperty('--at', `${at}%`);
}

function follow(e) {
  const box = compare.getBoundingClientRect();
  range.value = ((e.clientX - box.left) / box.width) * 100;
  show(range.value);
}

compare.addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  touched = true;
  compare.setPointerCapture(e.pointerId);
  follow(e);
});
compare.addEventListener('pointermove', (e) => {
  if (compare.hasPointerCapture(e.pointerId)) follow(e);
});
range.addEventListener('keydown', (e) => {
  const by = { ArrowLeft: -2, ArrowDown: -2, ArrowRight: 2, ArrowUp: 2 }[e.key];
  if (!by) return;
  e.preventDefault();
  touched = true;
  range.value = +range.value + by;
  show(range.value);
});
range.addEventListener('input', () => {
  touched = true;
  show(range.value);
});

// One slow sweep to its resting place on load, so it reads as a slider.
if (!still) {
  const from = 75;
  const to = +range.value;
  const start = performance.now() + 500;
  show(from);
  requestAnimationFrame(function sweep(now) {
    if (touched) return;
    const t = Math.min(Math.max((now - start) / 1400, 0), 1);
    show(from + (to - from) * (1 - (1 - t) ** 3));
    if (t < 1) requestAnimationFrame(sweep);
  });
}

// The shop: a click on a marked card ticks it off, and another brings its mark back. Until someone
// does, a pointer shows how, up to three times while the shop is on screen.
const shop = document.querySelector('.shop');
const cursor = shop.querySelector('.cursor');
const [illaoi] = shop.querySelectorAll('.mark');
let mine = false;
let playing = false;
let seen = false;
let left = 3;

function tick(mark, on) {
  mark.setAttribute('aria-pressed', on);
}

function stop() {
  if (mine) return;
  mine = true;
  cursor.classList.remove('in');
  illaoi.classList.remove('pressed');
}

shop.addEventListener('pointerenter', () => {
  if (!mine) tick(illaoi, false);
  stop();
});
for (const mark of shop.querySelectorAll('.mark')) {
  mark.addEventListener('click', () => {
    stop();
    tick(mark, mark.getAttribute('aria-pressed') !== 'true');
  });
}

async function demo() {
  if (playing) return;
  playing = true;
  // Each step waits, then runs only if nobody has taken over.
  const steps = [
    [1200, () => cursor.classList.add('in')],
    [1000, () => illaoi.classList.add('pressed')],
    [300, () => (illaoi.classList.remove('pressed'), tick(illaoi, true))],
    [700, () => cursor.classList.remove('in')],
    [2000, () => tick(illaoi, false)],
  ];
  while (seen && left-- > 0) {
    for (const [ms, step] of steps) {
      await wait(ms);
      if (mine) return;
      step();
    }
  }
  playing = false;
}

if (!still) {
  new IntersectionObserver(
    ([e]) => {
      seen = e.isIntersecting;
      if (seen && left > 0 && !mine) demo();
    },
    { threshold: 0.8 }
  ).observe(shop);
}
