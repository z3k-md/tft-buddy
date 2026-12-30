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
