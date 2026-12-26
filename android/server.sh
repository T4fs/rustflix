#!/bin/bash
# Builds the Rustflix server for the Android app: android/server.sh <abi> <output folder>
set -euo pipefail
OUT=$(realpath -m "$2")
API=24
TOOLS=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
case $1 in
  arm64-v8a)   TARGET=aarch64-linux-android;   CC=$TOOLS/aarch64-linux-android$API-clang ;;
  armeabi-v7a) TARGET=armv7-linux-androideabi; CC=$TOOLS/armv7a-linux-androideabi$API-clang ;;
  x86_64)      TARGET=x86_64-linux-android;    CC=$TOOLS/x86_64-linux-android$API-clang ;;
  *) echo "Unknown ABI $1"; exit 1 ;;
esac
cd "$(dirname "$0")/.."
rustup target add $TARGET
NAME=${TARGET//-/_}
export "CC_$NAME=$CC" "AR_$NAME=$TOOLS/llvm-ar" "CARGO_TARGET_${NAME^^}_LINKER=$CC" "CARGO_TARGET_${NAME^^}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
# The hidden browser only exists on a PC.
cargo build --release --locked --no-default-features --target $TARGET --bin rustflix
mkdir -p "$OUT"
cp target/$TARGET/release/rustflix "$OUT/librustflix.so"
ls -la "$OUT/librustflix.so"
