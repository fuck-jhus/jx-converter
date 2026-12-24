// Abre el programa en Windows y convierte las muestras pulsando los botones reales.
// Uso: node programa-windows.mjs <jx-converter.exe> <carpeta de trabajo>
import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

const [exe, work] = process.argv.slice(2).map(p => path.resolve(p));
const samples = path.join(import.meta.dirname, 'muestras');
fs.cpSync(samples, work, { recursive: true });
const files = fs.readdirSync(samples).map(f => path.join(work, f));

const app = spawn(exe, files, {
  env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9333' }, stdio: 'inherit',
});
let code = 0, page;
try {
  let browser;
  for (let i = 0; !browser; i++) {
    try { browser = await chromium.connectOverCDP('http://127.0.0.1:9333'); }
    catch (e) { if (i > 40) throw e; await new Promise(r => setTimeout(r, 500)); }
  }
  // La conexión puede abrirse antes que la ventana.
  const context = browser.contexts()[0];
  page = context.pages()[0] ?? await context.waitForEvent('page');
  page.on('pageerror', e => console.error('Error en la página:', e));
  const idle = () => page.waitForFunction(() => document.querySelector('#go').textContent !== 'Cancelar', null, { timeout: 120_000 });
  const cards = () => page.$$eval('.card', c => c.map(x => `${x.getAttribute('aria-label')}: ${x.querySelector('em')?.textContent}`));
  await page.waitForFunction(n => document.querySelectorAll('.card').length === n, files.length);
  // Las miniaturas se piden solo para lo que está a la vista.
  await page.waitForFunction(n => document.querySelectorAll('.card img').length >= n, 3, { timeout: 30_000 });
  await page.screenshot({ path: 'captura-1.png' });

  await page.click('#go');
  await page.waitForSelector('#load:not([hidden])');
  await page.waitForTimeout(700);
  assert.match(await page.textContent('#pct'), /^\d+%$/);
  await page.screenshot({ path: 'captura-carga.png' });
  await idle();
  await page.waitForSelector('#load', { state: 'hidden' });
  console.log(await cards(), await page.textContent('#info'));
  await page.screenshot({ path: 'captura-2.png' });
  const out = () => fs.readdirSync(path.join(work, 'Convertidos')).sort();
  assert.deepEqual(out(), ['clase.mp4', 'foto (1).jpg', 'foto.jpg', 'h264.mp4', 'hevc hdr.mp4', 'película ñandú.mp4', 'transparente.jpg', 'vp9.mp4', 'antiguo.mp4', 'camara.mp4'].sort());
  assert.equal((await cards()).filter(c => c.endsWith('Error')).length, 1);

  // Escoger el origen lleva al primer archivo de ese formato.
  await page.click('#wa');
  await page.screenshot({ path: 'captura-menu.png' });
  await page.click('#menu button:text-is("MKV")');
  assert.match(await page.getAttribute('.card.on', 'aria-label'), /\.mkv/);

  // Video a MP3.
  await page.click('.card[aria-label^="h264"]');
  await page.click('#opts button[value=MP3]');
  await page.click('#go');
  await idle();
  console.log(out());
  assert.equal(out().filter(f => f.endsWith('.mp3')).length, 7);

  // El resto de formatos de video, desde «Más» o desde el nombre gigante.
  for (const [format, ext] of [['GIF', 'gif'], ['WebM', 'webm'], ['MKV', 'mkv'], ['MOV', 'mov'], ['M4A', 'm4a'], ['WAV', 'wav']]) {
    await page.click('#wb');
    await page.click(`#menu button:text-is("${format}")`);
    await page.click('#go');
    await idle();
    await page.waitForSelector('#load', { state: 'hidden' });
    assert.equal(out().filter(f => f.endsWith('.' + ext)).length, 7, format);
  }
  console.log(out().length, 'archivos');
  for (const f of out()) assert.ok(fs.statSync(path.join(work, 'Convertidos', f)).size > 500, f);
  await page.screenshot({ path: 'captura-3.png' });
  console.log('Todo bien');
} catch (e) {
  console.error(e);
  code = 1;
  console.error(await page?.evaluate(() => document.body.innerText).catch(() => {}));
  await page?.screenshot({ path: 'captura-error.png', timeout: 5000 }).catch(() => {});
} finally { app.kill(); }
process.exit(code);
