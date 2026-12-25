# <img src="ui/icon.svg" alt="" width="40" align="top"> JX Converter

Convierte fotos y videos en tu propio equipo, sin subirlos a internet. Hay una web y un programa para Windows con la misma pantalla.

**[Descargar para Windows](https://github.com/fuck-jhus/jx-converter/releases/latest)**: es gratis. El instalador no está firmado, así que Windows puede mostrar un aviso; elige «Más información» y «Ejecutar de todas formas».

| | Web | Programa |
|---|---|---|
| Fotos: HEIC, AVIF, JPG, PNG, WebP, GIF, BMP, TIFF a JPG, PNG, WebP | sí | sí |
| Videos: MP4, MOV, MKV, WebM, MTS, 3GP | según el navegador | sí |
| Videos: AVI, WMV, FLV, MPG, VOB, OGV | no | sí |
| Videos a MP4, MOV, MKV, WebM, GIF, MP3, M4A, WAV | sí | sí |
| Subtítulos de texto | no | sí |

## Carpetas

- `core/`: motor en Rust. Se compila para Windows y para WebAssembly.
- `ui/`: la pantalla y la web. `engine-web.js` usa WebAssembly y WebCodecs; `engine-app.js` llama a Rust.
- `app/`: el programa (Tauri 2).
- `ffmpeg/build.sh`: compila el `ffmpeg.exe` recortado.

## Desarrollo

```sh
cd core && cargo test                                   # pruebas del motor
python3 -m http.server -d ui                            # web en http://localhost:8000
RUSTFLAGS="-C target-feature=+simd128" cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/jx_core.wasm ../ui/vendor/

./build-app-ui.sh                                       # desde la raíz
# primero compila ffmpeg.exe (ffmpeg/fuentes.sh y ffmpeg/build.sh)
# y cópialo a app/bin/ffmpeg-x86_64-pc-windows-gnu.exe
cd app && npx @tauri-apps/cli@2 build --target x86_64-pc-windows-gnu
```

## Pruebas y versiones

En cada cambio, GitHub Actions compila el instalador en Windows, lo instala y convierte `tests/muestras` con el programa abierto. Una etiqueta `v0.1.0` publica el instalador en Releases. La web se publica a mano con el flujo «Web», después de activar GitHub Pages.

El código es libre bajo la [licencia MIT](LICENSE). Los componentes de terceros conservan las suyas: [LICENCIAS.md](LICENCIAS.md).
