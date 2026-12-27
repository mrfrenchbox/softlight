// The phone remote's script. It keeps a line open to softlight, shows what
// softlight says is playing, and sends one short text per gesture (see
// `messages.rs`). It decides nothing: a button lights up when softlight
// says so, not when it is pressed. Names come from the show: they are only
// ever put in the page as text.
'use strict';

const TOKEN = 'softlight-jeton';
const NAME = 'softlight-nom';
const PING_EVERY = 1000;
const RETRY_AFTER = 1000;
const SLIDE_EVERY = 40;
const COLORS = [
  [255, 255, 255], [255, 170, 80], [255, 0, 0], [255, 90, 0], [255, 200, 0], [120, 255, 0],
  [0, 255, 0], [0, 255, 170], [0, 200, 255], [0, 0, 255], [130, 0, 255], [255, 0, 170],
];

const $ = (id) => document.getElementById(id);
let line = null;
let show = null; // what softlight last said (`remote/screen.rs`)
let bank = 0;
let group = null; // a place in show.groups; null: every fixture
let guest = false;
let listed = ''; // what the lists were built from
const held = new Set();
const sliding = {}; // when a finger last moved each slider

// ---- The line ----

// The Android app keeps the pairing itself (android/, Memory.java): a
// browser forgets it when the address of the computer changes.
const memory = () => window.SoftlightApp || localStorage;

function keep(key, value) {
  try { memory().setItem(key, value); } catch { /* private browsing: asked again next time */ }
}

function kept(key) {
  try { return memory().getItem(key); } catch { return null; }
}

function send(message) {
  if (line && line.readyState === WebSocket.OPEN) line.send(JSON.stringify(message));
}

function connect() {
  if (line || document.hidden) return;
  line = new WebSocket(`ws://${location.host}/ligne`);
  line.onopen = () => {
    const token = kept(TOKEN);
    if (token) send({ t: 'hello', token });
    else view('pair');
  };
  line.onmessage = (event) => {
    let said;
    try { said = JSON.parse(event.data); } catch { return; }
    hear(said);
  };
  line.onclose = () => {
    line = null;
    held.clear();
    if (!$('play').hidden || !$('lost').hidden) {
      $('lost-text').textContent = 'softlight ne répond pas. Vérifie le Wi-Fi et que la télécommande est allumée : ça revient tout seul.';
      view('lost');
    }
    setTimeout(connect, RETRY_AFTER);
  };
}

function hear(said) {
  if (said.t === 'paired') {
    keep(TOKEN, said.token);
  } else if (said.t === 'welcome') {
    guest = said.guest;
    $('guest').hidden = !guest;
    for (const id of ['blackout', 'auto', 'master-row']) $(id).hidden = guest;
    if (show) view('play');
  } else if (said.t === 'no') {
    refused(said.why);
  } else if (said.t === 'show') {
    show = said;
    view('play');
    draw();
  }
}

function refused(why) {
  const words = {
    code: "Ce n'est pas le bon code.",
    later: 'Trop de codes faux : attends 30 secondes, le code a changé.',
    error: "softlight n'a pas pu ajouter ce téléphone.",
  };
  if (why === 'unknown') {
    try { memory().removeItem(TOKEN); } catch { /* nothing was kept */ }
  }
  $('pair-error').textContent = words[why] || '';
  $('code').value = '';
  view('pair');
}

function view(name) {
  for (const id of ['pair', 'lost', 'play']) $(id).hidden = id !== name;
}

setInterval(() => send({ t: 'ping' }), PING_EVERY);
document.addEventListener('visibilitychange', () => {
  if (document.hidden) letGo();
  else connect();
});
addEventListener('pagehide', letGo);

// ---- What plays ----

function button(text, tint, on) {
  const made = document.createElement('button');
  made.textContent = text;
  if (tint) made.style.setProperty('--tint', tint);
  if (on) made.addEventListener('click', on);
  return made;
}

function fill(id, buttons) {
  $(id).replaceChildren(...buttons);
}

// The lists are built again only when they change: a cell held under a
// finger must not be replaced.
function draw() {
  const key = JSON.stringify([show.r, bank, group]);
  if (key !== listed) {
    listed = key;
    bank = Math.min(bank, Math.max(show.banks.length - 1, 0));
    if (group !== null && !(show.groups[group] || {}).f) group = null;
    lists();
  }
  document.querySelectorAll('[data-scene]').forEach((b) => b.classList.toggle('on', Number(b.dataset.scene) === show.scene));
  document.querySelectorAll('[data-cue]').forEach((b) => b.classList.toggle('on', show.on.includes(Number(b.dataset.cue))));
  $('bpm').textContent = show.bpm.toLocaleString('fr', { maximumFractionDigits: 1 });
  $('auto').classList.toggle('on', show.auto);
  $('auto').textContent = !show.auto ? 'Auto' : show.wait ? `Auto ${show.wait} s` : 'Auto en marche';
  $('blackout').classList.toggle('on', show.blackout);
  $('alert').hidden = !show.blackout;
  // Only cutting: lighting them is for softlight's screen. Not for guests.
  $('laser').hidden = guest || !show.laser;
  $('go-next').textContent = show.next === null ? '' : show.scenes[show.next].n;
  slide('master', show.master);
  slide('level', show.levels[group === null ? 0 : group + 1] ?? 0);
}

function lists() {
  fill('banks', show.banks.map((name, i) => {
    const made = button(name, null, () => { bank = i; draw(); });
    made.classList.toggle('on', i === bank);
    return made;
  }));
  $('banks').hidden = show.banks.length < 2;
  const here = (list) => list.map((item, i) => ({ item, i })).filter(({ item }) => item.b === bank).sort((a, b) => a.item.p - b.item.p);
  const scenes = here(show.scenes);
  const cues = here(show.cues);
  fill('scenes', scenes.map(({ item, i }) => {
    const made = button(item.n, item.c, () => send({ t: 'scene', r: show.r, i }));
    made.className = 'cell';
    made.dataset.scene = i;
    return made;
  }));
  fill('cues', cues.map(({ item, i }) => cue(item, i)));
  $('empty').hidden = scenes.length + cues.length > 0;
  const chip = (name, i) => {
    const made = button(name, null, () => { group = i; sliding.level = 0; draw(); });
    made.classList.toggle('on', group === i);
    return made;
  };
  fill('groups', [chip('Tout', null), ...show.groups.flatMap((item, i) => (item.f ? [chip(item.n, i)] : []))]);
  fill('palettes', show.palettes.map((item, i) => {
    const made = button(item.n, item.c, () => send({ t: 'palette', r: show.r, ...target(), i }));
    made.className = 'cell';
    return made;
  }));
  $('palettes-title').hidden = show.palettes.length === 0;
}

// A cue « tenue » plays while the finger is on it; any other starts or
// stops at each press.
function cue(item, i) {
  const made = button(item.n, item.c);
  made.className = item.held ? 'cell held' : 'cell';
  made.dataset.cue = i;
  if (!item.held) {
    made.addEventListener('click', () => {
      send({ t: 'cue', r: show.r, i, down: true });
      send({ t: 'cue', r: show.r, i, down: false });
    });
    return made;
  }
  made.addEventListener('pointerdown', (event) => {
    made.setPointerCapture(event.pointerId);
    held.add(i);
    send({ t: 'cue', r: show.r, i, down: true });
  });
  const up = () => {
    if (held.delete(i)) send({ t: 'cue', r: show.r, i, down: false });
  };
  made.addEventListener('pointerup', up);
  made.addEventListener('pointercancel', up);
  return made;
}

function letGo() {
  for (const i of held) send({ t: 'cue', r: show.r, i, down: false });
  held.clear();
}

$('go').addEventListener('click', () => send({ t: 'go' }));
$('previous').addEventListener('click', () => send({ t: 'previous' }));
// The finger's arrival, not its departure: a tempo is tapped.
$('tap').addEventListener('pointerdown', () => send({ t: 'tap' }));
$('blackout').addEventListener('click', () => show && send({ t: 'blackout', on: !show.blackout }));
$('laser-cut').addEventListener('click', () => show && send({ t: 'lasercut' }));
$('auto').addEventListener('click', () => {
  if (show && show.auto) send({ t: 'auto', on: false });
  else $('ask').hidden = false;
});
$('ask-no').addEventListener('click', () => { $('ask').hidden = true; });
$('ask-yes').addEventListener('click', () => {
  $('ask').hidden = true;
  send({ t: 'auto', on: true });
});

// ---- Sliders: at most one text every SLIDE_EVERY, the last one always ----

function slider(id, message) {
  const input = $(id);
  let waiting = null;
  const leave = () => {
    waiting = null;
    send(message(input.value / 100));
  };
  input.addEventListener('input', () => {
    sliding[id] = Date.now();
    $(`${id}-text`).textContent = `${input.value} %`;
    if (waiting === null) waiting = setTimeout(leave, SLIDE_EVERY);
  });
}

// What softlight says, unless the finger is on it.
function slide(id, value) {
  if (Date.now() - (sliding[id] || 0) < 600) return;
  $(id).value = Math.round(value * 100);
  $(`${id}-text`).textContent = `${Math.round(value * 100)} %`;
}

function target() {
  return group === null ? {} : { g: group };
}

slider('master', (v) => ({ t: 'master', v }));
slider('level', (v) => ({ t: 'dim', r: show.r, ...target(), v }));

// ---- Lights ----

fill('colors', COLORS.map((c) => {
  const made = button('', `rgb(${c.join(' ')})`, () => send({ t: 'color', r: show.r, ...target(), c }));
  made.className = 'swatch';
  made.setAttribute('aria-label', `Couleur ${c.join(', ')}`);
  return made;
}));
$('release').addEventListener('click', () => send({ t: 'release', r: show.r, ...target() }));

// The pad turns the heads by how far the finger went, as a touchpad moves
// a pointer: a finger lifted, or a lost Wi-Fi, leaves them where they are.
const pad = $('pad');
let finger = null;
let turned = [0, 0];
pad.addEventListener('pointerdown', (event) => {
  pad.setPointerCapture(event.pointerId);
  pad.classList.add('held');
  finger = [event.clientX, event.clientY];
});
pad.addEventListener('pointermove', (event) => {
  if (!finger) return;
  const size = pad.getBoundingClientRect();
  // Across the pad: a quarter of the travel; a tenth of that when fine.
  const share = ($('fine').checked ? 0.025 : 0.25) / size.width;
  turned = [turned[0] + (event.clientX - finger[0]) * share, turned[1] - (event.clientY - finger[1]) * share];
  finger = [event.clientX, event.clientY];
});
for (const end of ['pointerup', 'pointercancel']) {
  pad.addEventListener(end, () => {
    finger = null;
    pad.classList.remove('held');
  });
}
setInterval(() => {
  if (turned[0] === 0 && turned[1] === 0) return;
  send({ t: 'turn', r: show.r, ...target(), x: turned[0], y: turned[1] });
  turned = [0, 0];
}, SLIDE_EVERY);

// ---- Tabs and pairing ----

document.querySelectorAll('[data-tab]').forEach((tab) => tab.addEventListener('click', () => {
  document.querySelectorAll('[data-tab]').forEach((other) => {
    other.classList.toggle('on', other === tab);
    $(`tab-${other.dataset.tab}`).hidden = other !== tab;
  });
}));

$('name').value = kept(NAME) || (/iPhone|iPad|Android/.exec(navigator.userAgent) || ['Téléphone'])[0];
$('pair-form').addEventListener('submit', (event) => {
  event.preventDefault();
  $('pair-error').textContent = '';
  keep(NAME, $('name').value);
  send({ t: 'pair', code: $('code').value, name: $('name').value });
});
document.addEventListener('contextmenu', (event) => event.preventDefault());

view('lost');
connect();
