// Motor de la web: fotos con el núcleo Rust en WebAssembly, videos con WebCodecs (Mediabunny).
export const hint = 'Se convierten en tu equipo. No se suben a internet.';
export const unreadable = ['AVI'];
export const openLabel = 'Guardar';
export const saveLabel = n => (n > 1 ? `Guardar los ${n}` : 'Guardar');
export const parallel = Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 2) - 1));

// --- Trabajadores para fotos ---
const pool = [], waiting = [];
function lease() {
  const free = pool.find(w => !w.busy);
  if (free) { free.busy = true; return Promise.resolve(free); }
  if (pool.length < parallel) {
    const w = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    w.busy = true;
    pool.push(w);
    return Promise.resolve(w);
  }
  return new Promise(r => waiting.push(r));
}
function release(w) {
  const next = waiting.shift();
  if (next) next(w); else w.busy = false;
}
async function photo(file, job) {
  const w = await lease();
  try {
    return await new Promise((res, rej) => {
      w.onmessage = e => (e.data.error ? rej(new Error(e.data.error)) : res(e.data.blob));
      w.onerror = () => rej(new Error('No se pudo iniciar el convertidor de fotos.'));
      w.postMessage({ file, ...job });
    });
  } finally { release(w); }
}

// --- Videos ---
let mb;
const bunny = () => (mb ??= (async () => {
  if (!('VideoEncoder' in window)) throw new Error('Este navegador no puede convertir video. Prueba con Chrome o Edge, o usa el programa.');
  const m = await import('./vendor/mediabunny.min.js');
  // Firefox y Chrome en Linux no codifican AAC: se añade un codificador propio.
  if (!(await m.canEncodeAudio('aac'))) {
    globalThis[Symbol.for('@mediabunny/aac-encoder:workerUrl')] = new URL('./vendor/mediabunny-aac-encoder.worker.js', import.meta.url).href;
    (await import('./vendor/mediabunny-aac-encoder.min.js')).registerAacEncoder();
  }
  return m;
})().catch(e => { mb = null; throw e; }));

const LIMIT = 1.5 * 2 ** 30;

async function video(file, { format, quality, signal, progress }) {
  const m = await bunny();
  if (file.size > LIMIT) throw new Error('Es demasiado grande para el navegador. Usa el programa.');
  const input = new m.Input({ source: new m.BlobSource(file), formats: m.ALL_FORMATS });
  try {
    let track, sound;
    try { track = await input.getPrimaryVideoTrack(); sound = await input.getPrimaryAudioTrack(); }
    catch { throw new Error('El navegador no puede leer este video. Usa el programa.'); }
    if (format === 'MP3') return await mp3(m, input, sound, quality, signal, progress);
    if (!track) throw new Error('No se encontró video en el archivo.');
    const hdr = await track.hasHighDynamicRange();
    const level = [m.QUALITY_VERY_HIGH, m.QUALITY_HIGH, m.QUALITY_MEDIUM][quality];
    const target = new m.BufferTarget();
    const output = new m.Output({ format: new m.Mp4OutputFormat({ fastStart: 'in-memory' }), target });
    let ctx;
    const conv = await m.Conversion.init({
      input, output, showWarnings: false,
      video: {
        codec: 'avc', quality: level,
        // El lienzo del navegador adapta los colores HDR a una pantalla normal.
        ...(hdr && {
          process: s => {
            ctx ??= new OffscreenCanvas(s.displayWidth, s.displayHeight).getContext('2d');
            s.draw(ctx, 0, 0);
            return ctx.canvas;
          },
        }),
      },
      audio: { codec: 'aac' },
    });
    const lost = conv.discardedTracks.filter(d => d.track.type !== 'subtitle');
    if (!conv.isValid || lost.some(d => d.track.type === 'video')) throw new Error('El navegador no puede decodificar este video. Usa el programa.');
    await execute(conv, signal, progress);
    const warn = [];
    if (lost.length) warn.push('Se guardó sin una pista de audio que el navegador no admite');
    if (conv.discardedTracks.length > lost.length) warn.push('Los subtítulos se omitieron');
    return { blob: new Blob([target.buffer], { type: 'video/mp4' }), warn: warn.join('. ') };
  } finally { input.dispose(); }
}

async function execute(conv, signal, progress) {
  conv.onProgress = progress;
  const stop = () => conv.cancel();
  signal.addEventListener('abort', stop, { once: true });
  try { await conv.execute(); } finally { signal.removeEventListener('abort', stop); }
  if (signal.aborted) throw new Error('Cancelado');
}

let mp3Ready;
async function mp3(m, input, sound, quality, signal, progress) {
  if (!sound) throw new Error('Este video no tiene audio.');
  // Ningún navegador codifica MP3: se usa un codificador en WebAssembly.
  mp3Ready ??= import('./vendor/mediabunny-mp3-encoder.min.js').then(e => {
    globalThis[Symbol.for('@mediabunny/mp3-encoder:workerUrl')] = new URL('./vendor/mediabunny-mp3-encoder.worker.js', import.meta.url).href;
    e.registerMp3Encoder();
  });
  await mp3Ready;
  const target = new m.BufferTarget();
  const conv = await m.Conversion.init({
    input, output: new m.Output({ format: new m.Mp3OutputFormat(), target }), tracks: 'primary', showWarnings: false,
    video: { discard: true },
    audio: { codec: 'mp3', bitrate: [256e3, 192e3, 128e3][quality], ...((await sound.getNumberOfChannels()) > 2 && { numberOfChannels: 2 }) },
  });
  if (!conv.isValid) throw new Error('El navegador no puede leer el audio de este video. Usa el programa.');
  await execute(conv, signal, progress);
  return { blob: new Blob([target.buffer], { type: 'audio/mpeg' }) };
}

async function videoThumb(file) {
  const m = await bunny();
  const input = new m.Input({ source: new m.BlobSource(file), formats: m.ALL_FORMATS });
  try {
    const track = await input.getPrimaryVideoTrack();
    if (!track || !(await track.canDecode())) return null;
    const sink = new m.CanvasSink(track, { width: 360 });
    const start = await track.getFirstTimestamp();
    const shot = (await sink.getCanvas(start + 0.5)) ?? (await sink.getCanvas(start));
    if (!shot) return null;
    const c = shot.canvas;
    const blob = c.convertToBlob ? await c.convertToBlob({ type: 'image/jpeg' }) : await new Promise(r => c.toBlob(r, 'image/jpeg'));
    return URL.createObjectURL(blob);
  } finally { input.dispose(); }
}

export async function thumb(it) {
  if (it.video) return videoThumb(it.src.file);
  return URL.createObjectURL(await photo(it.src.file, { task: 'thumb' }));
}

const EXT = { JPG: 'jpg', PNG: 'png', WebP: 'webp', MP4: 'mp4', MP3: 'mp3' };
export async function convert(it, opts) {
  const name = it.name.replace(/\.[^.]*$/, '') + '.' + EXT[opts.format];
  if (it.video) return { name, ...(await video(it.src.file, opts)) };
  return { name, blob: await photo(it.src.file, { task: 'convert', format: opts.format, quality: opts.quality }) };
}

// --- Guardar ---
async function download(name, blob) {
  if (window.claude?.use) {
    const d = await window.claude.use('downloads');
    if (!d) throw new Error('Aquí no se pueden guardar archivos.');
    return void (await d.save({ filename: name, data: blob }));
  }
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60_000);
}
export const open = it => download(it.result.name, it.result.blob);

const CRC = Uint32Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n; });
async function crc32(blob) {
  let c = -1;
  const r = blob.stream().getReader();
  for (let x; !(x = await r.read()).done;) for (const b of x.value) c = CRC[(c ^ b) & 255] ^ (c >>> 8);
  return (c ^ -1) >>> 0;
}
// ZIP sin comprimir: las fotos y videos ya vienen comprimidos.
export async function zip(files) {
  const parts = [], central = [], used = new Set();
  let at = 0;
  const now = new Date();
  const time = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
  const date = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
  for (const { name, blob } of files) {
    let unique = name;
    for (let n = 1; used.has(unique.toLowerCase()); n++) unique = name.replace(/(\.[^.]*)$/, ` (${n})$1`);
    used.add(unique.toLowerCase());
    const label = new TextEncoder().encode(unique);
    const common = new DataView(new ArrayBuffer(26));
    [[0, 20], [2, 0x800], [4, 0], [6, time], [8, date], [22, label.length], [24, 0]].forEach(([o, v]) => common.setUint16(o, v, true));
    [[10, await crc32(blob)], [14, blob.size], [18, blob.size]].forEach(([o, v]) => common.setUint32(o, v, true));
    const tail = new DataView(new ArrayBuffer(14));
    tail.setUint32(10, at, true);
    parts.push(new Uint8Array([80, 75, 3, 4]), common, label, blob);
    central.push(new Uint8Array([80, 75, 1, 2, 20, 0]), common, tail, label);
    at += 30 + label.length + blob.size;
  }
  const size = central.reduce((n, p) => n + p.byteLength, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true); end.setUint16(10, files.length, true);
  end.setUint32(12, size, true); end.setUint32(16, at, true);
  return new Blob([...parts, ...central, end], { type: 'application/zip' });
}
export async function save(items) {
  const files = items.map(i => i.result);
  if (files.length === 1) return download(files[0].name, files[0].blob);
  // El formato ZIP básico llega a 4 GB; por encima se guardan uno a uno.
  if (files.reduce((n, f) => n + f.blob.size, 0) > 4e9) { for (const f of files) await download(f.name, f.blob); return; }
  return download('Convertidos.zip', await zip(files));
}

// --- Entrada ---
export const head = async src => ({ bytes: new Uint8Array(await src.file.slice(0, 64).arrayBuffer()), size: src.file.size });
const wrap = files => [...files].map(file => ({ name: file.name, file }));
export function pick(input, exts) {
  input.accept = exts.map(e => '.' + e).join();
  return new Promise(res => {
    input.onchange = () => { res(wrap(input.files)); input.value = ''; };
    input.oncancel = () => res([]);
    input.click();
  });
}
export function setup({ add, over }) {
  let depth = 0;
  addEventListener('dragenter', e => { e.preventDefault(); if (++depth === 1) over(true); });
  addEventListener('dragleave', () => { if (!--depth) over(false); });
  addEventListener('dragover', e => e.preventDefault());
  addEventListener('drop', e => { e.preventDefault(); depth = 0; over(false); add(wrap(e.dataTransfer.files)); });
  addEventListener('paste', e => { if (e.clipboardData?.files.length) add(wrap(e.clipboardData.files)); });
}
