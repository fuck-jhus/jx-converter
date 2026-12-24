#!/usr/bin/env bash
# Compila un ffmpeg.exe recortado para Windows desde Linux (mingw-w64).
# Uso: build.sh <carpeta con las fuentes ff/ x264/ zimg/ dav1d/ lame/> <prefijo>
set -euo pipefail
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
cd "$SRC/ff" && ./configure --prefix="$P" --arch=x86_64 --target-os=mingw32 --cross-prefix=$H- --cc=$CC --cxx=$CXX --pkg-config=pkg-config --pkg-config-flags=--static \
  --extra-cflags="-I$P/include" --extra-ldflags="-L$P/lib -static" --enable-gpl --enable-libx264 --enable-libzimg --enable-libdav1d --enable-libmp3lame \
  --disable-everything --disable-autodetect --disable-network --disable-doc --disable-debug --disable-ffplay --disable-ffprobe --disable-avdevice \
  --enable-w32threads --enable-parsers --enable-bsfs --enable-protocol=file,pipe \
  --enable-demuxer=mov,matroska,avi --enable-muxer=mp4,mp3,image2pipe,null \
  --enable-encoder=libx264,libmp3lame,aac,movtext,mjpeg,wrapped_avframe,pcm_s16le \
  --enable-decoder=h264,hevc,vp8,vp9,libdav1d,mpeg4,msmpeg4v1,msmpeg4v2,msmpeg4v3,mpeg1video,mpeg2video,mjpeg,h263,wmv1,wmv2,wmv3,vc1,prores,dvvideo,dnxhd,theora,cinepak,huffyuv,ffv1,rawvideo,png \
  --enable-decoder=aac,mp3float,mp2float,ac3,eac3,dca,truehd,opus,vorbis,flac,alac,wmav1,wmav2,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,pcm_alaw,pcm_mulaw,adpcm_ms,adpcm_ima_wav \
  --enable-decoder=subrip,ass,ssa,movtext,webvtt,text \
  --enable-filter=scale,format,zscale,tonemap,crop,transpose,hflip,vflip,rotate,null,copy,aresample,aformat,anull,trim,atrim,setpts,asetpts
make -j$J ffmpeg.exe
$H-strip ffmpeg.exe -o "$P/ffmpeg.exe"
ls -l "$P/ffmpeg.exe"
