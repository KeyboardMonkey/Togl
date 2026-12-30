// The demo panel. It follows the layout rules of the app: one list of tiles,
// four columns, five rows to a page, a wide tile takes two columns.
const root = document.documentElement;
const $ = (s) => document.querySelector(s);
const COLS = 4, ROWS = 5;

// key, label, text when on, text when off, on at the start, kind
// Kinds: 'admin' needs admin rights, 'never' cannot be used here, 'city' and
// 'turn' go to the next choice, 'opens' starts a program of Windows in the app,
// 'bin' asks before it empties.
const TILES = [
  ['hdr', 'HDR', 'On', 'Off', true],
  ['refresh', 'Refresh rate', '120 Hz', '60 Hz', true],
  ['contrast', 'Contrast theme', 'On', 'Off', false],
  ['dark', 'Dark mode', 'On', 'Off', false],
  ['mutemic', 'Mute mic', 'Muted', 'Live', false],
  ['bluetooth', 'Bluetooth', 'On', 'Off', true],
  ['awake', 'Keep awake', 'On', 'Off', false],
  ['performance', 'Best performance', 'On', 'Off', false],
  ['taskbar', 'Auto-hide taskbar', 'On', 'Off', false],
  ['hidden', 'Hidden files', 'Shown', 'Hidden', false],
  ['clock', 'Clock', '', '', false, 'opens'],
  ['language', 'Language', '', '', false, 'turn'],
  ['clock2', 'Second clock', '', '', false, 'city'],
  ['clock3', 'Third clock', '', '', false, 'city'],
  ['snip', 'Screenshot', '', 'Snipping Tool', false, 'opens'],
  ['note', 'Quick note', '', 'Sticky Notes', false, 'opens'],
  ['wifi', 'Wi-Fi', 'On', 'Off', true],
  ['dnd', 'Do not disturb', 'On', 'Off', false],
  ['tint', 'Night tint', 'On', 'Off', false],
  ['currency', 'Currency', '', 'Only in the app', false, 'never'],
  ['shutdown', 'Shutdown timer', 'In 60 min', 'Off', false],
  ['recyclebin', 'Recycle Bin', '', '', false, 'bin'],
  ['energysaver', 'Energy saver', '', 'Only on battery', false, 'never'],
  ['camera', 'Camera', 'On', 'Off', true, 'admin'],
  ['micdevice', 'Mic device', 'On', 'Off', true, 'admin'],
  ['speakerdevice', 'Speaker device', 'On', 'Off', true, 'admin'],
  ['extensions', 'File extensions', 'Shown', 'Hidden', true],
  ['desktopicons', 'Desktop icons', 'Shown', 'Hidden', true],
  ['lanwifi', 'Wi-Fi off on LAN', 'On', 'Off', false],
  ['metered', 'Metered Wi-Fi', 'On', 'Off', false],
  ['ethernet', 'Ethernet', 'On', 'Off', true, 'admin'],
  ['mouseaccel', 'Mouse accel.', 'On', 'Off', false],
  ['animations', 'Animations', 'On', 'Off', !matchMedia('(prefers-reduced-motion: reduce)').matches],
].map(([key, label, yes, no, on, only]) => ({ key, label, yes, no, on, only, wide: true }));

const SMALL = ['clock2', 'clock3', 'snip', 'note', 'recyclebin', 'energysaver'];
const CITIES = [['New York', 'America/New_York'], ['Tokyo', 'Asia/Tokyo'], ['London', 'Europe/London'], ['Karachi', 'Asia/Karachi'], ['Berlin', 'Europe/Berlin'], ['Sydney', 'Australia/Sydney']];
const LANGUAGES = ['English', 'German', 'French'];

const FIRST = [...TILES];
const firstSizes = () => TILES.forEach((t) => { t.wide = !SMALL.includes(t.key); });
firstSizes();
const by = Object.fromEntries(TILES.map((t) => [t.key, t]));
const grid = $('.tiles'), panel = $('#panel'), editButton = $('.edit');
let page = 0, editing = false, unlocked = false, drag = null;

const use = (id) => `<svg class="ico" aria-hidden="true"><use href="#${id}"/></svg>`;
const locked = (t) => t.only === 'never' || (t.only === 'admin' && !unlocked);

for (const t of TILES) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'tile';
  b.innerHTML = `${use('t-' + t.key.replace(/\d$/, ''))}<span><b></b><small></small></span><i class="grip"></i>`;
  b.querySelector('b').textContent = t.label;
  b.addEventListener('click', () => { if (!editing && !locked(t)) press(t); });
  b.addEventListener('keydown', (e) => editKey(e, t));
  b.addEventListener('pointerdown', (e) => grab(e, t));
  b.classList.toggle('clock', t.key.startsWith('clock'));
  b.classList.toggle('captioned', ['snip', 'note', 'recyclebin', 'energysaver'].includes(t.key));
  t.el = b;
  grid.append(b);
}

by.clock2.at = 0;
by.clock3.at = 1;
by.language.at = 0;
by.recyclebin.at = 0;
const BIN = ['12 items', 'Empty it?', 'Empty'];

function press(t) {
  if (t.only === 'city' || t.only === 'turn') {
    const taken = t.only === 'city' ? by[t.key === 'clock2' ? 'clock3' : 'clock2'].at : -1;
    const count = (t.only === 'city' ? CITIES : LANGUAGES).length;
    do t.at = (t.at + 1) % count; while (t.at === taken);
    draw();
  } else if (t.only === 'opens') {
    t.note = true;
    draw();
    clearTimeout(t.timer);
    t.timer = setTimeout(() => { t.note = false; draw(); }, 1600);
  } else if (t.only === 'bin') {
    t.at = Math.min(t.at + 1, 2);
    draw();
    clearTimeout(t.timer);
    if (t.at === 1) t.timer = setTimeout(() => { t.at = 0; draw(); }, 4000);
  } else set(t, !t.on);
}

// The two lines of a tile that is no switch.
function lines(t) {
  const time = (timeZone) => new Date().toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit', timeZone });
  if (t.key === 'language') return [t.label, LANGUAGES[t.at]];
  if (t.only === 'bin') return [t.label, BIN[t.at]];
  if (t.only === 'city') return [time(CITIES[t.at][1]), CITIES[t.at][0]];
  const note = t.wide ? 'Opens in the app' : 'In the app';
  if (t.key === 'clock') return [time(), t.note ? note : new Date().toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short' })];
  return [t.label, t.note ? note : t.wide ? t.no : t.key === 'note' ? 'Note' : t.label];
}

function write(t) {
  const [top, bottom] = lines(t);
  t.el.querySelector('b').textContent = top;
  t.el.querySelector('small').textContent = bottom;
  if (!editing) t.el.setAttribute('aria-label', t.key.startsWith('clock') ? `${t.label}: ${top}, ${bottom}` : `${t.label}: ${bottom}`);
}
// Ticks just after each full second, so that the clocks are never late.
(function seconds() {
  for (const t of [by.clock, by.clock2, by.clock3]) if (!t.el.hidden) write(t);
  setTimeout(seconds, 1005 - (Date.now() % 1000));
})();

// What a tile changes on this page.
const effects = {
  dark(on) {
    root.dataset.theme = on ? 'dark' : 'light';
    $('.day-night').setAttribute('aria-checked', on);
    colour();
  },
  contrast(on) { root.toggleAttribute('data-contrast', on); colour(); },
  tint(on) { root.toggleAttribute('data-tint', on); },
  animations(on) { root.toggleAttribute('data-still', !on); },
  taskbar(on) { root.toggleAttribute('data-autohide', on); },
  desktopicons(on) { root.toggleAttribute('data-noicons', !on); },
  hidden(on) { $('.ghost').hidden = !on; },
  extensions(on) { document.querySelectorAll('.ext').forEach((e) => { e.hidden = !on; }); },
  wifi(on) { $('#tray-wifi').classList.toggle('off', !on); },
};

function colour() {
  $('meta[name=theme-color]').content = getComputedStyle(root).getPropertyValue('--wall').trim();
}

function set(t, on) {
  t.on = on;
  effects[t.key]?.(on);
  if (t.key === 'dark') {
    try { localStorage.setItem('togl-theme', on ? 'dark' : 'light'); } catch { /* storage is blocked */ }
  }
  draw();
}

function place() {
  let p = 0, row = 0, col = 0;
  for (const t of TILES) {
    const span = t.wide ? 2 : 1;
    if (col + span > COLS) { col = 0; row++; }
    if (row === ROWS) { row = 0; p++; }
    Object.assign(t, { page: p, row, col, span });
    col += span;
  }
  return p + 1;
}

function draw() {
  const pages = place();
  page = Math.min(page, pages - 1);
  for (const t of TILES) {
    const { el } = t, off = locked(t);
    el.hidden = t.page !== page;
    el.style.gridArea = `${t.row + 1} / ${t.col + 1} / auto / span ${t.span}`;
    el.classList.toggle('on', t.on && !off);
    el.classList.toggle('small', !t.wide);
    el.setAttribute('aria-disabled', off && !editing);
    const text = t.only === 'admin' && off ? 'Needs admin' : t.on ? t.yes : t.no;
    el.querySelector('small').textContent = t.key === 'energysaver' && !t.wide ? 'Saver' : text;
    el.setAttribute('aria-label', editing ? `${t.label}, ${t.wide ? 'wide' : 'small'}` : `${t.label}: ${text}`);
    if (t.key === 'mutemic') el.querySelector('use').setAttribute('href', t.on ? '#t-mutemic' : '#t-micdevice');
    const plain = ['opens', 'city', 'turn', 'bin'].includes(t.only);
    if (plain) write(t);
    if (editing || off || plain) el.removeAttribute('aria-pressed'); else el.setAttribute('aria-pressed', t.on);
  }
  $('.unlock').hidden = editing || unlocked || !TILES.some((t) => t.only === 'admin' && t.page === page);
  $('.reset').hidden = !editing;
  const dots = $('.pages');
  if (dots.children.length !== pages) {
    dots.replaceChildren(...Array.from({ length: pages }, (_, i) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.setAttribute('aria-label', `Page ${i + 1} of ${pages}`);
      b.addEventListener('click', () => { page = i; draw(); });
      return b;
    }));
  }
  [...dots.children].forEach((b, i) => b.setAttribute('aria-current', i === page));
}

// Arranging
function edit(on) {
  editing = on;
  panel.classList.toggle('editing', on);
  $('.head strong').textContent = on ? 'Drag to move, pull to resize' : 'Togl';
  editButton.setAttribute('aria-pressed', on);
  editButton.setAttribute('aria-label', on ? 'Done' : 'Arrange the tiles');
  editButton.querySelector('use').setAttribute('href', on ? '#i-check' : '#i-pencil');
  draw();
}

function move(t, to) {
  const from = TILES.indexOf(t);
  if (to < 0 || to >= TILES.length || to === from) return;
  TILES.splice(to, 0, ...TILES.splice(from, 1));
  draw();
}

function editKey(e, t) {
  if (!editing) return;
  if (e.key === 'Enter' || e.key === ' ') {
    e.preventDefault();
    t.wide = !t.wide;
    draw();
  } else if (e.shiftKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
    e.preventDefault();
    move(t, TILES.indexOf(t) + (e.key === 'ArrowLeft' ? -1 : 1));
    page = t.page;
    draw();
    t.el.focus();
  }
}

function grab(e, t) {
  if (!editing || e.button) return;
  e.preventDefault();
  t.el.focus({ preventScroll: true });
  t.el.setPointerCapture(e.pointerId);
  const box = t.el.getBoundingClientRect();
  drag = { t, grip: e.target.classList.contains('grip'), x: e.clientX, dx: e.clientX - box.left, dy: e.clientY - box.top, moved: false };
  t.el.onpointermove = pull;
  t.el.onpointerup = t.el.onpointercancel = drop;
}

function pull(e) {
  const { t } = drag;
  if (drag.grip) {
    const d = e.clientX - drag.x;
    if (Math.abs(d) > 24 && t.wide !== d > 0) { t.wide = d > 0; drag.x = e.clientX; drag.moved = true; draw(); }
    return;
  }
  t.el.classList.add('dragged');
  const under = document.elementFromPoint(e.clientX, e.clientY)?.closest('.tile');
  const other = under && under !== t.el && TILES.find((o) => o.el === under);
  if (other && other !== drag.last) { drag.last = other; move(t, TILES.indexOf(other)); } else if (!other) drag.last = null;
  if (t.page !== page) { page = t.page; draw(); }
  const g = grid.getBoundingClientRect();
  t.el.style.transform = `translate(${e.clientX - g.left - t.el.offsetLeft - drag.dx}px, ${e.clientY - g.top - t.el.offsetTop - drag.dy}px)`;
}

function drop() {
  const { t, grip, moved } = drag;
  t.el.onpointermove = t.el.onpointerup = t.el.onpointercancel = null;
  t.el.classList.remove('dragged');
  t.el.style.transform = '';
  if (grip && !moved) t.wide = !t.wide;
  drag = null;
  draw();
}

// The bars
for (const [id, run] of [
  ['brightness', (v) => root.style.setProperty('--dim', (100 - v) / 150)],
  ['volume', (v) => {
    const icon = v ? '#i-speaker' : '#i-speaker-muted';
    $('#tray-sound use').setAttribute('href', icon);
    $('#volume').parentElement.querySelector('use').setAttribute('href', icon);
  }],
]) {
  const input = document.getElementById(id);
  const show = () => {
    input.style.setProperty('--at', (input.value - input.min) / (input.max - input.min));
    input.nextElementSibling.value = input.value;
    run(Number(input.value));
  };
  input.addEventListener('input', show);
  show();
}

// Everything around the panel
editButton.addEventListener('click', () => edit(!editing));
$('.unlock').addEventListener('click', () => { unlocked = true; draw(); });
$('.reset').addEventListener('click', () => { TILES.splice(0, TILES.length, ...FIRST); firstSizes(); page = 0; draw(); });
$('.close').addEventListener('click', () => { open(false); tray.focus(); });
$('.day-night').addEventListener('click', () => set(by.dark, !by.dark.on));

const tray = $('.tray-togl');
function open(on) {
  panel.classList.toggle('closed', !on);
  tray.setAttribute('aria-expanded', on);
}
tray.addEventListener('click', () => open(panel.classList.contains('closed')));
panel.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (editing) edit(false); else { open(false); tray.focus(); }
});
$('#arrange-now').addEventListener('click', () => { open(true); edit(true); });

const clock = $('.tray time');
function tick() {
  const now = new Date();
  clock.innerHTML = '<span></span><span></span>';
  clock.children[0].textContent = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  clock.children[1].textContent = now.toLocaleDateString([], { day: '2-digit', month: '2-digit', year: 'numeric' });
  setTimeout(tick, 60500 - (now % 60000));
}
tick();

by.dark.on = root.dataset.theme === 'dark';
for (const t of TILES) effects[t.key]?.(t.on);
draw();
