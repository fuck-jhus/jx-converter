# Componentes de terceros

- **FFmpeg 8.1.2**, con x264, zimg, dav1d, libvpx (BSD), Opus (BSD) y LAME (LGPL). Se incluye como programa aparte (`ffmpeg.exe`) bajo la GPL versión 2 o posterior. Código: <https://github.com/FFmpeg/FFmpeg/tree/n8.1.2>. x264: <https://github.com/mirror/x264>. zimg: <https://github.com/sekrit-twc/zimg/tree/release-3.0.6>. dav1d: <https://github.com/videolan/dav1d/tree/1.5.1>. LAME: <https://github.com/lameproject/lame>. libvpx: <https://github.com/webmproject/libvpx/tree/v1.15.2>. Opus: <https://github.com/xiph/opus/tree/v1.4>. Las versiones exactas están en `ffmpeg/fuentes.sh` y se compila con `ffmpeg/build.sh`, sin cambios en el código.
- **heifer**, **image**, **jpeg-encoder** y **Tauri**: MIT o Apache-2.0. jpeg-encoder incluye código del Independent JPEG Group.
- **libwebp**: BSD de 3 cláusulas.
- **Mediabunny** (solo en la web): MPL-2.0. Sus codificadores AAC y MP3 contienen código de FFmpeg y LAME.
- **Archivo** (tipografía): SIL Open Font License 1.1.
