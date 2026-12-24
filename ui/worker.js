// Convierte una foto a la vez con el núcleo Rust.
const url = new URL('./vendor/jx_core.wasm', import.meta.url);
let mod, core;
async function load() {
  mod ??= await WebAssembly.compile(await (await fetch(url)).arrayBuffer());
  core ??= (await WebAssembly.instantiate(mod, {})).exports;
}
const mem = (p, n) => new Uint8Array(core.memory.buffer, p >>> 0, n);
function call(fn, bytes, ...args) {
  const p = core.alloc(bytes.length);
  mem(p, bytes.length).set(bytes);
  const code = core[fn](p, bytes.length, ...args);
  const out = mem(core.out_ptr(), core.out_len());
  if (code) throw new Error(new TextDecoder().decode(out));
  return out;
}
const TYPE = { JPG: 'image/jpeg', PNG: 'image/png', WebP: 'image/webp' };

async function webp(bytes, quality) {
  const out = call('webp_begin', bytes);
  const [w, h] = new Uint32Array(out.slice(0, 8).buffer);
  if (w > 16383 || h > 16383) throw new Error('WebP no admite más de 16383 píxeles por lado');
  const canvas = new OffscreenCanvas(w, h);
  canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(out.slice(8).buffer), w, h), 0, 0);
  const blob = await canvas.convertToBlob({ type: 'image/webp', quality: [0.9, 0.8, 0.65][quality] });
  if (blob.type !== 'image/webp') throw new Error('Este navegador no crea WebP. Elige JPG o PNG, o usa el programa.');
  return call('webp_end', new Uint8Array(await blob.arrayBuffer()));
}

// Un GIF llega cuadro a cuadro; el trabajador queda reservado hasta terminarlo.
function gif({ task, pixels, width, height, ms }) {
  if (task === 'gif-begin') return core.gif_begin();
  if (task === 'gif-end') {
    core.gif_end();
    return new Blob([mem(core.out_ptr(), core.out_len()).slice()], { type: 'image/gif' });
  }
  const p = core.alloc(pixels.length);
  mem(p, pixels.length).set(pixels);
  if (core.gif_frame(p, pixels.length, width, height, ms)) throw new Error('No se pudo crear el GIF.');
}

onmessage = async ({ data }) => {
  const { file, task, format, quality } = data;
  try {
    await load();
    if (task.startsWith('gif')) return postMessage({ blob: gif(data) });
    const bytes = new Uint8Array(await file.arrayBuffer());
    let out;
    if (task === 'thumb') out = call('thumbnail', bytes, 420);
    else if (format === 'WebP') out = await webp(bytes, quality);
    else out = call('convert', bytes, format === 'PNG' ? 1 : 0, quality);
    postMessage({ blob: new Blob([out.slice()], { type: task === 'thumb' ? 'image/jpeg' : TYPE[format] }) });
  } catch (e) {
    // Tras un fallo interno la memoria de WebAssembly no es fiable: se crea otra.
    if (e instanceof WebAssembly.RuntimeError) { core = null; e = new Error('El archivo está dañado o es demasiado grande.'); }
    postMessage({ error: e.message });
  } finally {
    if (core && !/^gif-(begin|frame)/.test(task) && core.memory.buffer.byteLength > 400e6) core = null;
  }
};
