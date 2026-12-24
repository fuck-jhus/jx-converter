#!/usr/bin/env bash
# Compila un ffmpeg.exe recortado para Windows desde Linux (mingw-w64).
# Uso: build.sh <carpeta con las fuentes ff/ x264/ zimg/ dav1d/ lame/ vpx/ opus/> <prefijo>
set -euo pipefail
HERE=$(realpath "$(dirname "$0")")
SRC=$(realpath "$1"); mkdir -p "$2"; P=$(realpath "$2"); H=x86_64-w64-mingw32; J=${JOBS:-3}
export CC=$H-gcc-posix CXX=$H-g++-posix AR=$H-gcc-ar-posix RANLIB=$H-gcc-ranlib-posix
export PKG_CONFIG_LIBDIR=$P/lib/pkgconfig
cd "$SRC/x264" && ./configure --host=$H --cross-prefix=$H- --prefix="$P" --enable-static --disable-cli --disable-opencl --bit-depth=8 && make -j$J && make install
cd "$SRC/zimg" && ./autogen.sh && ./configure --host=$H --prefix="$P" --enable-static --disable-shared && make -j$J && make install
cd "$SRC/lame" && ./configure --host=$H --prefix="$P" --enable-static --disable-shared --disable-frontend --disable-decoder --enable-nasm && make -j$J && make install
cat > "$SRC/cross.txt" <<C
[binaries]
c = '$H-gcc-posix'
cpp = '$H-g++-posix'
ar = '$H-gcc-ar-posix'
strip = '$H-strip'
windres = '$H-windres'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
C
cd "$SRC/dav1d" && rm -rf b && meson setup b --cross-file "$SRC/cross.txt" --prefix "$P" --libdir lib --buildtype release --default-library static -Denable_tools=false -Denable_tests=false && ninja -C b install
cd "$SRC/opus" && rm -rf b && meson setup b --cross-file "$SRC/cross.txt" --prefix "$P" --libdir lib --buildtype release --default-library static -Dtests=disabled -Dextra-programs=disabled -Ddocs=disabled && ninja -C b install
cd "$SRC/vpx" && CROSS=$H- LD=$CXX ./configure --target=x86_64-win64-gcc --prefix="$P" --as=nasm --enable-static --disable-shared --disable-examples --disable-tools --disable-docs --disable-unit-tests --disable-vp8 --disable-vp9-decoder && make -j$J && make install
cd "$SRC/ff" && ./configure --prefix="$P" --arch=x86_64 --target-os=mingw32 --cross-prefix=$H- --cc=$CC --cxx=$CXX --pkg-config=pkg-config --pkg-config-flags=--static \
  --extra-cflags="-I$P/include" --extra-ldflags="-L$P/lib -static" --enable-gpl --enable-libx264 --enable-libzimg --enable-libdav1d --enable-libmp3lame \
  --enable-libvpx --enable-libopus $(cat "$HERE/componentes.txt")
make -j$J ffmpeg.exe
$H-strip ffmpeg.exe -o "$P/ffmpeg.exe"
ls -l "$P/ffmpeg.exe"
