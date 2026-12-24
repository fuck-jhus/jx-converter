// Pantalla única para la web y el programa. Cada uno aporta su "motor":
//   pick(), fromFiles(), thumb(item), convert(item, opciones), save(items) ...
const native = '__TAURI__' in window;
const engine = await import(native ? './engine-app.js' : './engine-web.js');

const COLOR = { HEIC: '#ffc900', JPG: '#ff6a45', PNG: '#35aefc', WebP: '#ff8ac4', MOV: '#00c49a', MKV: '#9adb3c', AVI: '#ffa62b', WebM: '#4fd8e0', MP4: '#8f9bff', MP3: '#ff7d9c', AVIF: '#c6e052', GIF: '#5ed6a8', BMP: '#f0a6f5', TIFF: '#d9b48a', WMV: '#6fb0ff', FLV: '#ff6b6b', MPG: '#e6c27a', MTS: '#7de0b0', '3GP': '#c8a4ff', OGV: '#f2e25c', M4A: '#ffb38f', WAV: '#b5dfe6' };
const NAME = { heic: 'HEIC', heif: 'HEIC', jpg: 'JPG', jpeg: 'JPG', png: 'PNG', webp: 'WebP', mov: 'MOV', mkv: 'MKV', avi: 'AVI', webm: 'WebM', mp4: 'MP4', m4v: 'MP4', wmv: 'WMV', asf: 'WMV', flv: 'FLV', f4v: 'MP4', mpg: 'MPG', mpeg: 'MPG', vob: 'MPG', mts: 'MTS', m2ts: 'MTS', ts: 'MTS', '3gp': '3GP', '3g2': '3GP', ogv: 'OGV', avif: 'AVIF', gif: 'GIF', bmp: 'BMP', tif: 'TIFF', tiff: 'TIFF' };
const VIDEO = ['MOV', 'MKV', 'AVI', 'WebM', 'MP4', 'WMV', 'FLV', 'MPG', 'MTS', '3GP', 'OGV'];
const PHOTO_TO = ['JPG', 'PNG', 'WebP'], VIDEO_TO = ['MP4', 'MOV', 'MKV', 'WebM', 'GIF', 'MP3', 'M4A', 'WAV'];

const $ = id => document.getElementById(id);
const S = { items: [], on: null, from: 'HEIC', to: 'JPG', videoTo: 'MP4', quality: 0, run: null };
let nextId = 1;

const calm = matchMedia('(prefers-reduced-motion:reduce)');
const EASE = 'cubic-bezier(.2,.8,.2,1)';
const move = (el, from, ms = 280) => el.animate(from, { duration: calm.matches ? 0 : ms, easing: EASE });

const isVideo = () => VIDEO.includes(S.on?.from ?? S.from);
const target = it => (it.video ? S.videoTo : S.to);
const pending = () => S.items.filter(i => i.state === 'wait');
const done = () => S.items.filter(i => i.state === 'ok');
const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

// Reconoce el formato por el contenido; el nombre solo decide si el contenido no lo aclara.
function detect(b, name) {
  const byName = NAME[name.split('.').pop().toLowerCase()];
  const text = (from, to) => String.fromCharCode(...b.slice(from, to));
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'JPG';
  if (text(1, 4) === 'PNG') return 'PNG';
  if (text(0, 4) === 'GIF8') return 'GIF';
  if (text(0, 4) === 'RIFF' && text(8, 12) === 'WEBP') return 'WebP';
  if (text(0, 4) === 'RIFF' && text(8, 12) === 'AVI ') return 'AVI';
  if (b[0] === 0x1a && b[1] === 0x45 && b[2] === 0xdf && b[3] === 0xa3) return text(4, 64).includes('webm') ? 'WebM' : 'MKV';
  if (text(4, 8) === 'ftyp') {
    const brands = text(8, Math.min(64, b[2] * 256 + b[3]));
    if (/avi[fs]/.test(brands)) return 'AVIF';
    if (/hei[cxms]|hev[cx]|mif1|msf1/.test(brands)) return 'HEIC';
    return brands.startsWith('qt') ? 'MOV' : brands.startsWith('3g') ? '3GP' : 'MP4';
  }
  if (b[0] === 0x30 && b[1] === 0x26 && b[2] === 0xb2 && b[3] === 0x75) return 'WMV';
  if (text(0, 3) === 'FLV') return 'FLV';
  if (text(0, 4) === 'OggS') return 'OGV';
  if (!b[0] && !b[1] && b[2] === 1 && (b[3] === 0xba || b[3] === 0xb3)) return 'MPG';
  return byName;
}

async function add(list) {
  const bad = [];
  const heads = await Promise.all(list.map(src => engine.head(src).catch(() => ({ bytes: new Uint8Array(), size: 0 }))));
  for (const [n, src] of list.entries()) {
    const from = detect(heads[n].bytes, src.name);
    if (!from) { bad.push(src.name); continue; }
    if (src.path && S.items.some(i => i.src.path === src.path)) continue;
    const it = { id: nextId++, src, name: src.name, size: heads[n].size, from, video: VIDEO.includes(from), state: 'wait', p: 0 };
    S.items.push(it);
    S.on ??= it;
    $('cards').append(card(it));
    it.el.style.setProperty('--i', Math.min(n, 10));
    seen.observe(it.el);
  }
  render();
  if (bad.length) say(bad.length === 1 ? `${bad[0]} no es un formato admitido.` : `${bad.length} archivos no son de un formato admitido.`);
}

function card(it) {
  const el = document.createElement('button');
  el.className = 'card';
  el.innerHTML = '<i></i>';
  el.firstChild.textContent = it.from;
  el.firstChild.style.background = COLOR[it.from];
  el.onclick = () => { S.on = it; render(); };
  it.el = el;
  el._item = it;
  return el;
}

// Las miniaturas se piden solo cuando la foto está a la vista.
const seen = new IntersectionObserver(es => {
  for (const e of es) {
    if (!e.isIntersecting) continue;
    seen.unobserve(e.target);
    const it = e.target._item;
    engine.thumb(it).then(url => {
      if (!url || !S.items.includes(it)) return;
      const img = new Image();
      img.alt = '';
      img.onload = () => it.el.querySelector('i')?.replaceWith(img);
      img.src = it.thumb = url;
    }).catch(() => {});
  }
}, { root: $('cards'), rootMargin: '200px' });

let note = '';
function say(text) { note = text; render(); note = ''; }

function paint(it) {
  const { el, state } = it;
  el.classList.toggle('on', it === S.on);
  el.setAttribute('aria-pressed', it === S.on);
  el.setAttribute('aria-label', `${it.name}, a ${it.out ?? target(it)}`);
  if (it.painted !== state) {
    it.painted = state;
    el.querySelectorAll('em,u').forEach(n => n.remove());
    const tag = (name, text, cls = '') => el.append(Object.assign(document.createElement(name), { textContent: text, className: cls }));
    if (state === 'ok') tag('em', 'Listo');
    if (state === 'bad') tag('em', 'Error', 'bad');
    if (state === 'go') tag('u', '');
  }
  if (state === 'go') el.querySelector('u').style.width = `${Math.max(4, it.p * 100)}%`;
}

function describe(it) {
  if (!it) return '';
  if (it.state === 'bad') return `${it.name}: ${it.error}`;
  if (it.state === 'go') return `${it.name}: ${it.p ? Math.round(it.p * 100) + ' %' : 'convirtiendo'}`;
  if (it.state === 'ok') return `${it.result.name}${it.result.warn ? '. ' + it.result.warn : ''}`;
  return it.name;
}

function action(text, fn) {
  const b = document.createElement('button');
  b.textContent = text;
  b.onclick = fn;
  return b;
}

// El nombre viejo deja su lugar al nuevo, que sube desde abajo.
function word(el, text) {
  const span = el.firstChild;
  if (span.textContent === text) return;
  span.textContent = text;
  move(span, { opacity: [0, 1], translate: ['0 .4em', '0 0'] }, 350);
}

let lastOn, actsKey, optsKind;
function render() {
  const it = S.on;
  const video = isVideo();
  const from = it?.from ?? S.from, to = it?.out ?? (video ? S.videoTo : S.to);
  $('from').style.background = COLOR[from];
  $('to').style.background = COLOR[to];
  word($('wa'), from);
  word($('wb'), to);
  $('wa').disabled = $('wb').disabled = !!S.run;
  $('wa').setAttribute('aria-label', `Desde ${from}. Cambiar formato`);
  $('wb').setAttribute('aria-label', `Se convierte a ${to}. Cambiar formato`);
  $('drop').hidden = S.items.length > 0;
  $('cards').hidden = !S.items.length;
  S.items.forEach(paint);
  if (it !== lastOn) {
    it?.el.scrollIntoView({ inline: 'center', block: 'nearest', behavior: calm.matches || S.run ? 'instant' : 'smooth' });
    lastOn = it;
  }
  // Para video, los tres más usados quedan a mano y el resto está en «Más».
  let kind = PHOTO_TO;
  if (video) kind = ['MP4', 'MP3', ['MP4', 'MP3'].includes(S.videoTo) ? 'GIF' : S.videoTo];
  if (kind.join() !== optsKind) {
    optsKind = kind.join();
    $('opts').setAttribute('aria-label', video ? 'Convertir videos a' : 'Convertir fotos a');
    $('opts').replaceChildren(...kind.map(f => { const b = action(f, () => setFormat(f)); b.value = f; return b; }));
    if (video) $('opts').append(Object.assign(action('Más', openTarget), { className: 'more' }));
  }
  for (const b of $('opts').children) { if (b.value) b.setAttribute('aria-pressed', b.value === (video ? S.videoTo : S.to)); b.disabled = !!S.run; }
  $('quality').disabled = !!S.run;
  $('quality').textContent = `Calidad ${QUALITY[S.quality][0].toLowerCase()}`;

  const text = note || (it ? describe(it) : engine.hint);
  if ($('info').textContent !== text) {
    $('info').textContent = text;
    if (!S.run) move($('info'), { opacity: [0, 1], translate: ['0 6px', '0 0'] });
  }
  const key = [it?.id, it?.state, !!S.run, S.items.length > 1].join();
  if (key !== actsKey) {
    actsKey = key;
    const acts = [];
    if (it && it.state === 'ok') acts.push(action(engine.openLabel, () => engine.open(it).catch(fail)));
    if (it && !S.run) acts.push(action('Quitar', () => remove(it)));
    if (S.items.length > 1 && !S.run) acts.push(action('Quitar todo', () => [...S.items].forEach(remove)));
    $('acts').replaceChildren(...acts);
  }

  const n = pending().length, ok = done().length;
  $('go').disabled = !S.run && !n && !ok;
  $('go').textContent = S.run ? 'Cancelar' : n ? `Convertir ${n}` : ok ? engine.saveLabel(ok) : 'Convertir';
}

const fail = e => say(e?.message ?? String(e));

function remove(it) {
  if (S.run) return;
  const i = S.items.indexOf(it);
  if (i < 0) return;
  S.items.splice(i, 1);
  // La tarjeta se encoge y las demás cierran el hueco.
  const { width } = getComputedStyle(it.el);
  it.el.disabled = true;
  move(it.el, { width: [width, '0px'], opacity: [1, 0], scale: [1, .6], borderWidth: [null, '0px'] }, 240).finished.then(() => it.el.remove());
  if (it.thumb?.startsWith('blob:')) URL.revokeObjectURL(it.thumb);
  if (S.on === it) S.on = S.items[i] ?? S.items[i - 1] ?? null;
  render();
}

// Cambiar el formato o la calidad vuelve a dejar pendiente lo que afecta.
function reset(filter) {
  for (const it of S.items) if (it.state !== 'wait' && filter(it)) Object.assign(it, { state: 'wait', p: 0, out: null, result: null, error: null });
}

// Las opciones son las del archivo elegido: las de foto o las de video.
function setFormat(f) {
  const video = isVideo(), key = video ? 'videoTo' : 'to';
  if (S.run || f === S[key]) return;
  S[key] = f;
  reset(i => i.video === video);
  render();
}

// Un solo menú para las franjas de formatos y para la calidad.
function openMenu(cls, label, anchor, columns, current, choose, dress) {
  const menu = $('menu');
  // Si otro menú aún se está cerrando, este entra desde el principio.
  menu.hidden = true;
  menu.style = 'transition:none';
  menu.offsetWidth;
  menu.className = `menu ${cls}`;
  menu.style = '';
  menu.style.setProperty('--n', columns[0].length);
  menu.setAttribute('aria-label', label);
  menu.replaceChildren(...columns.map(list => {
    const col = document.createElement('div');
    col.append(...list.map((v, i) => {
      const b = action(v, () => { closeMenu(); choose(v); });
      dress(b, v);
      b.style.setProperty('--i', i);
      b.setAttribute('aria-pressed', v === current);
      return b;
    }));
    return col;
  }));
  menu.offsetWidth;
  menu.hidden = false;
  menu.returnTo = anchor;
  menu.querySelector('[aria-pressed=true]')?.focus({ preventScroll: true });
}

// Tocar un nombre gigante abre las franjas de color con todos los formatos de ese lado.
const stripe = (b, f) => { b.style.background = COLOR[f]; };
function openSource() {
  const known = [...new Set(Object.values(NAME))].filter(f => !engine.unreadable.includes(f));
  openMenu('a', 'Formato de origen', $('wa'), [known.filter(f => !VIDEO.includes(f)), known.filter(f => VIDEO.includes(f))],
    $('wa').innerText.trim(), setSource, stripe);
}
function openTarget() {
  openMenu('b', 'Formato de destino', $('wb'), [isVideo() ? VIDEO_TO : PHOTO_TO], $('wb').innerText.trim(), setFormat, stripe);
}

const QUALITY = [['Alta', 'Casi idéntica al original'], ['Media', 'Buen equilibrio'], ['Ligera', 'Archivos más pequeños']];
function openQuality() {
  const button = $('quality');
  openMenu('q-menu', 'Calidad', button, [[0, 1, 2]], S.quality, setQuality, (b, q) => {
    b.textContent = QUALITY[q][0];
    b.append(Object.assign(document.createElement('small'), { textContent: QUALITY[q][1] }));
  });
  const at = button.getBoundingClientRect();
  $('menu').style.left = `${Math.max(12, Math.min(at.left, innerWidth - 240))}px`;
  $('menu').style.bottom = `${innerHeight - at.top + 6}px`;
}
function setQuality(q) {
  if (q === S.quality) return;
  S.quality = q;
  reset(i => i.out !== 'PNG' && i.out !== 'WAV');
  render();
}

function closeMenu() {
  if ($('menu').hidden) return;
  $('menu').hidden = true;
  $('menu').returnTo.focus({ preventScroll: true });
}

// Sin archivos, solo prepara la pantalla. Con archivos, va al primero de ese formato o pide uno.
function setSource(f) {
  S.from = f;
  const it = S.items.find(i => i.from === f);
  if (it) S.on = it;
  else if (S.items.length) choose(f);
  render();
}

function choose(format) {
  const exts = Object.keys(NAME).filter(e => !format || NAME[e] === format);
  engine.pick($('file'), exts).then(async list => {
    await add(list);
    const it = format && S.items.findLast(i => i.from === format);
    if (it) { S.on = it; render(); }
  }).catch(fail);
}

// Pantalla de carga: el color del formato nuevo avanza sobre el del original.
const wait = ms => new Promise(r => setTimeout(r, ms));
function remaining(s) {
  if (s == null) return 'Calculando el tiempo';
  if (s < 5) return 'Casi listo';
  if (s < 55) return `Faltan unos ${Math.ceil(s / 5) * 5} segundos`;
  const min = Math.max(1, Math.round(s / 60));
  if (min < 60) return min === 1 ? 'Falta un minuto aproximadamente' : `Faltan unos ${min} minutos`;
  return `Faltan unas ${Math.floor(min / 60)} h ${min % 60} min`;
}

function loading(batch) {
  const weight = it => it.size + 3e5; // lo que cuesta abrir y guardar cualquier archivo
  const total = batch.reduce((sum, it) => sum + weight(it), 0);
  const ended = it => it.state === 'ok' || it.state === 'bad';
  const start = performance.now();
  let samples = [{ t: 0, p: 0 }], left = null, last = 0, p = 0, shown = 0, frame;
  const tick = () => {
    const t = (performance.now() - start) / 1000;
    p = batch.reduce((sum, it) => sum + weight(it) * (ended(it) ? 1 : it.state === 'go' ? it.p : 0), 0) / total;
    // La velocidad de los últimos 15 segundos se adapta cuando cambia el tipo de archivo.
    samples.push({ t, p });
    while (samples.length > 2 && t - samples[0].t > 15) samples.shift();
    const speed = (p - samples[0].p) / (t - samples[0].t);
    if (t > 1.5 && speed > 0) {
      const raw = (1 - p) / speed;
      left = left == null ? raw : Math.max(0, left - (t - last)) * 0.8 + raw * 0.2;
    }
    last = t;
    const pct = Math.floor(p * 100 + 1e-6);
    const it = S.on, n = batch.filter(ended).length;
    $('load').style.background = COLOR[it.from];
    $('fill').style.background = COLOR[it.out ?? target(it)];
    $('pct').setAttribute('aria-valuenow', pct);
    $('count').textContent = batch.length > 1 ? `${n} de ${batch.length} archivos` : `${it.from} a ${it.out ?? target(it)}`;
    $('left').textContent = n === batch.length ? 'Listo' : remaining(left);
    $('now').textContent = it.name;
    document.title = `${pct}% · JX Converter`;
  };
  // El número y el color avanzan sin saltos hacia el progreso real.
  let before = start;
  const glide = now => {
    shown += (p - shown) * (1 - Math.exp(-(now - before) / 120));
    if (calm.matches || Math.abs(p - shown) < .005) shown = p;
    before = now;
    $('fill').style.setProperty('--p', shown);
    $('pct').textContent = `${Math.floor(shown * 100 + 1e-6)}%`;
    frame = requestAnimationFrame(glide);
  };
  // Una conversión instantánea no necesita pantalla de carga.
  const show = setTimeout(() => {
    tick();
    glide(performance.now());
    $('load').hidden = false;
    $('app').inert = true;
    $('stop').focus({ preventScroll: true });
  }, 250);
  const timer = setInterval(tick, 250);
  return async cancelled => {
    clearTimeout(show);
    clearInterval(timer);
    if (!$('load').hidden && !cancelled) {
      tick();
      $('stop').disabled = true;
      await wait(800);
      $('stop').disabled = false;
    }
    cancelAnimationFrame(frame);
    $('app').inert = false;
    $('load').hidden = true;
    document.title = 'JX Converter';
    $('go').focus({ preventScroll: true });
  };
}

async function run() {
  const ctl = S.run = new AbortController();
  const close = loading(pending());
  const failed = S.items.filter(i => i.state === 'bad').length;
  const one = async it => {
    Object.assign(it, { state: 'go', p: 0, out: target(it) });
    S.on = it;
    render();
    try {
      it.result = await engine.convert(it, {
        format: it.out, quality: S.quality, signal: ctl.signal,
        progress: p => { it.p = Math.min(1, p); paint(it); if (S.on === it) $('info').textContent = describe(it); },
      });
      it.state = 'ok';
    } catch (e) {
      if (ctl.signal.aborted) Object.assign(it, { state: 'wait', p: 0, out: null });
      else { it.state = 'bad'; it.error = e?.message ?? String(e); }
    }
    render();
  };
  const worker = async queue => { while (!ctl.signal.aborted && queue.length) await one(queue.shift()); };
  const photos = pending().filter(i => !i.video), videos = pending().filter(i => i.video);
  await Promise.all(Array.from({ length: engine.parallel }, () => worker(photos)));
  await worker(videos);
  await close(ctl.signal.aborted);
  S.run = null;
  const bad = S.items.filter(i => i.state === 'bad');
  if (bad.length > failed) S.on = bad[0];
  if (ctl.signal.aborted) say('Conversión cancelada.');
  else if (bad.length > failed && S.items.length > 1) say(`${plural(done().length, 'archivo listo', 'archivos listos')} y ${bad.length} con error. ${describe(bad[0])}`);
  else render();
}

$('go').onclick = () => {
  if (S.run) S.run.abort();
  else if (pending().length) run();
  else engine.save(done()).catch(fail);
};
$('stop').onclick = () => S.run?.abort();
$('wa').onclick = openSource;
$('wb').onclick = openTarget;
addEventListener('pointerdown', e => { if (!$('menu').contains(e.target)) closeMenu(); });
$('quality').onclick = openQuality;
addEventListener('resize', closeMenu);
$('add').onclick = $('drop').onclick = () => choose();
$('cards').addEventListener('wheel', e => { if (!e.deltaX) $('cards').scrollLeft += e.deltaY; }, { passive: true });
addEventListener('keydown', e => {
  if (!$('menu').hidden) {
    const all = [...$('menu').querySelectorAll('button')], i = all.indexOf(document.activeElement);
    const go = { ArrowDown: 1, ArrowUp: -1, Tab: e.shiftKey ? -1 : 1 }[e.key];
    if (e.key === 'Escape') closeMenu();
    if (go) { e.preventDefault(); all[(i + go + all.length) % all.length].focus(); }
    return;
  }
  if (!$('load').hidden) return;
  const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (!step || !S.items.length) return;
  e.preventDefault();
  S.on = S.items[Math.max(0, Math.min(S.items.length - 1, S.items.indexOf(S.on) + step))];
  render();
  S.on.el.focus({ preventScroll: true });
});
engine.setup({ add, over: on => document.body.classList.toggle('over', on), folder: $('folder'), fail });
render();
