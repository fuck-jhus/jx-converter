#!/usr/bin/env bash
# Descarga las fuentes en la carpeta indicada. Versiones fijas.
set -euo pipefail
mkdir -p "$1" && cd "$1"
get() {
  curl -fsSL --retry 3 -o "$1.tgz" "$2"
  mkdir -p "$1" && tar xzf "$1.tgz" -C "$1" --strip-components=1
}
get ff https://github.com/FFmpeg/FFmpeg/archive/refs/tags/n8.1.2.tar.gz
get x264 https://github.com/mirror/x264/archive/31e19f92f00c7003fa115047ce50978bc98c3a0d.tar.gz
get zimg https://github.com/sekrit-twc/zimg/archive/refs/tags/release-3.0.6.tar.gz
get dav1d https://github.com/videolan/dav1d/archive/refs/tags/1.5.1.tar.gz
get lame https://github.com/lameproject/lame/archive/1f5cc9487284d5950343aa5d4f70de433468070a.tar.gz
get vpx https://github.com/webmproject/libvpx/archive/refs/tags/v1.15.2.tar.gz
get opus https://github.com/xiph/opus/archive/refs/tags/v1.4.tar.gz
echo 'PACKAGE_VERSION="1.4"' > opus/package_version # el archivo de GitHub no la trae
