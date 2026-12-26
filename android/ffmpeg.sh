#!/bin/bash
# Builds FFmpeg for the Android app: only its LGPL parts, with the video chip of the phone as H.264 encoder.
#   android/ffmpeg.sh <abi> <output folder>
# Needs the Android NDK in $ANDROID_NDK_HOME, and git, meson, ninja, nasm and pkg-config.
set -euo pipefail
ABI=$1
OUT=$(realpath -m "$2")
PATCH=$(realpath "$(dirname "$0")/ffmpeg.patch")
API=24
FFMPEG=n8.1.4   # https://github.com/FFmpeg/FFmpeg, LGPL 2.1 or later
DAV1D=1.5.5     # https://github.com/videolan/dav1d, BSD 2-Clause: reads AV1 video and AVIF pictures
TOOLS=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
case $ABI in
  arm64-v8a)   TRIPLE=aarch64-linux-android;    ARCH=aarch64; CPU=armv8-a; MORE=--enable-neon ;;
  armeabi-v7a) TRIPLE=armv7a-linux-androideabi; ARCH=arm;     CPU=armv7-a; MORE=--enable-neon ;;
  x86_64)      TRIPLE=x86_64-linux-android;     ARCH=x86_64;  CPU=x86-64;  MORE= ;;
  *) echo "Unknown ABI $ABI"; exit 1 ;;
esac
CC=$TOOLS/$TRIPLE$API-clang
WORK=$(mktemp -d)
cd "$WORK"

git clone -q --depth 1 -b $DAV1D https://github.com/videolan/dav1d.git
cat > cross.txt <<EOF
[binaries]
c = '$CC'
ar = '$TOOLS/llvm-ar'
strip = '$TOOLS/llvm-strip'
nasm = 'nasm'
[host_machine]
system = 'android'
cpu_family = '$ARCH'
cpu = '$CPU'
endian = 'little'
EOF
meson setup build-dav1d dav1d --cross-file cross.txt --buildtype release --default-library static \
  --prefix "$WORK/deps" --libdir lib -Denable_tools=false -Denable_tests=false > dav1d.log || { cat dav1d.log; exit 1; }
ninja -C build-dav1d install > dav1d.log || { tail -40 dav1d.log; exit 1; }

git clone -q --depth 1 -b $FFMPEG https://github.com/FFmpeg/FFmpeg.git
cd FFmpeg
git apply "$PATCH"
# Phones with memory pages of 16 KB only load programs that are prepared for them.
export PKG_CONFIG_LIBDIR=$WORK/deps/lib/pkgconfig
./configure --prefix="$WORK/done" --target-os=android --enable-cross-compile --arch=$ARCH --cpu=$CPU $MORE \
  --cc="$CC" --ld="$CC" --ar="$TOOLS/llvm-ar" --nm="$TOOLS/llvm-nm" --ranlib="$TOOLS/llvm-ranlib" --strip="$TOOLS/llvm-strip" \
  --pkg-config=pkg-config --pkg-config-flags=--static --extra-ldflags="-Wl,-z,max-page-size=16384" \
  --enable-shared --disable-static --enable-pic --disable-debug --disable-doc --disable-ffplay --disable-autodetect \
  --enable-zlib --enable-jni --enable-mediacodec --enable-libdav1d \
  --disable-indevs --enable-indev=lavfi --disable-outdevs \
  --disable-encoders --enable-encoder=h264_mediacodec,aac,png,mjpeg,webvtt,wrapped_avframe,rawvideo,pcm_s16le \
  --disable-muxers --enable-muxer=hls,mpegts,webvtt,image2,image2pipe,null,rawvideo \
  > configure.log || { tail -30 ffbuild/config.log; exit 1; }
grep -E "^License|h264_mediacodec" configure.log
make -j"$(nproc)" > make.log 2>&1 || { tail -40 make.log; exit 1; }
make install > /dev/null

mkdir -p "$OUT/licenses"
cp "$WORK"/done/lib/lib*.so "$OUT/"
# Android only unpacks files that are named like libraries.
cp "$WORK/done/bin/ffmpeg" "$OUT/libffmpeg.so"
cp "$WORK/done/bin/ffprobe" "$OUT/libffprobe.so"
"$TOOLS/llvm-strip" "$OUT"/*.so
cp COPYING.LGPLv2.1 "$OUT/licenses/FFmpeg-LGPL-2.1.txt"
cp "$WORK/dav1d/COPYING" "$OUT/licenses/dav1d-BSD-2-Clause.txt"
{ echo "FFmpeg $FFMPEG, source: https://github.com/FFmpeg/FFmpeg/tree/$FFMPEG"
  echo "with one change: https://github.com/T4fs/rustflix/blob/main/android/ffmpeg.patch"
  echo "Built by android/ffmpeg.sh in https://github.com/T4fs/rustflix with:"
  sed -n 's/^# \(.*configure .*\)/\1/p' ffbuild/config.log | head -1; } > "$OUT/licenses/FFmpeg-source.txt"
ls -la "$OUT"
rm -rf "$WORK"
