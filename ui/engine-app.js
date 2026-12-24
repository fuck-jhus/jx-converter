// Motor del programa: todo el trabajo lo hace Rust; aquí solo se le pide.
const { core, event, dialog } = window.__TAURI__;

export const hint = 'Los originales no se tocan.';
export const unreadable = [];
export const openLabel = 'Ver en la carpeta';
export const saveLabel = () => 'Abrir carpeta';
export const parallel = Math.max(1, Math.min(8, navigator.hardwareConcurrency || 4));

let folder = localStorage.getItem('folder') || null;
let signalInUse;

const wrap = paths => paths.map(p => ({ path: p, name: p.split(/[\\/]/).pop() }));

export async function pick(_input, exts) {
  const got = await dialog.open({ multiple: true, filters: [{ name: 'Fotos y videos', extensions: exts }, { name: 'Todos los archivos', extensions: ['*'] }] });
  return wrap(got ?? []);
}

export async function head(src) {
  const [bytes, size] = await core.invoke('head', { path: src.path });
  return { bytes: new Uint8Array(bytes), size };
}

export async function thumb(it) {
  const jpg = await core.invoke('thumb', { path: it.src.path, video: it.video });
  return URL.createObjectURL(new Blob([jpg], { type: 'image/jpeg' }));
}

export async function convert(it, { format, quality, signal, progress }) {
  if (signal !== signalInUse) {
    signalInUse = signal;
    signal.ready = core.invoke('set_cancel', { cancel: false });
    signal.addEventListener('abort', () => core.invoke('set_cancel', { cancel: true }), { once: true });
  }
  await signal.ready;
  const channel = new core.Channel();
  channel.onmessage = progress;
  return core.invoke('convert', { path: it.src.path, folder, format, quality, progress: channel });
}

const reveal = paths => core.invoke('reveal', { paths });
export const open = it => reveal([it.result.path]);
export const save = items => reveal(items.slice(0, 50).map(i => i.result.path));

export function setup({ add, over, folder: button, fail }) {
  const show = () => {
    button.textContent = folder ? wrap([folder])[0].name || folder : 'Convertidos';
    button.title = folder ? `Se guarda en ${folder}. Toca para cambiar.` : 'Se guarda en «Convertidos», junto a cada original. Toca para cambiar.';
    button.setAttribute('aria-label', button.title);
  };
  button.hidden = false;
  button.onclick = async () => {
    try {
      folder = await dialog.open({ directory: true, title: 'Elige dónde guardar' });
      if (folder) localStorage.setItem('folder', folder); else localStorage.removeItem('folder');
      show();
    } catch (e) { fail(e); }
  };
  show();
  event.listen('tauri://drag-enter', () => over(true));
  event.listen('tauri://drag-leave', () => over(false));
  event.listen('tauri://drag-drop', e => { over(false); add(wrap(e.payload.paths)); });
  core.invoke('initial_files').then(p => p.length && add(wrap(p))).catch(fail);
}
