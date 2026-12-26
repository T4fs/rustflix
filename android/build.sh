#!/bin/bash
# Puts the Android app together without Gradle: android/build.sh <output.apk> <abi> [abi...]
# Expects the programs in android/native/<abi>/ (see server.sh and ffmpeg.sh). The result still has to be signed.
# With DEBUG=1 the page inside the app can be inspected, which the tests need.
set -euo pipefail
APK=$(realpath -m "$1"); shift
cd "$(dirname "$0")"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
# "1.1.0-beta" becomes the number 10100 for Android and "1.1 (beta)" for people.
IFS=. read -r A B C <<< "${VERSION%%-*}"
CODE=$((A * 10000 + B * 100 + C))
NAME=${VERSION%%-*}; NAME=${NAME%.0}
case $VERSION in *-*) NAME="$NAME (${VERSION#*-})" ;; esac
TOOLS=$ANDROID_HOME/build-tools/$(ls "$ANDROID_HOME/build-tools" | grep -E '^[0-9.]+$' | sort -V | tail -1)
PLATFORM=$ANDROID_HOME/platforms/$(ls "$ANDROID_HOME/platforms" | grep -E '^android-[0-9]+$' | sort -V | tail -1)/android.jar
OUT=$(mktemp -d)
mkdir -p "$OUT"/{gen,classes,dex,assets,pack/lib}
for ABI in "$@"; do
  mkdir -p "$OUT/pack/lib/$ABI"
  cp native/"$ABI"/*.so "$OUT/pack/lib/$ABI/"
  cp -r native/"$ABI"/licenses "$OUT/assets/"
done
"$TOOLS/aapt2" compile --dir res -o "$OUT/res.zip"
"$TOOLS/aapt2" link -o "$OUT/base.apk" -I "$PLATFORM" --manifest AndroidManifest.xml --java "$OUT/gen" -A "$OUT/assets" \
  --min-sdk-version 24 --target-sdk-version 34 --version-code $CODE --version-name "$NAME" ${DEBUG:+--debug-mode} "$OUT/res.zip"
javac -nowarn -source 8 -target 8 -classpath "$PLATFORM" -d "$OUT/classes" $(find src "$OUT/gen" -name '*.java') 2>&1 | grep -v "warning:\|^Note:" || true
"$TOOLS/d8" --release --min-api 24 --lib "$PLATFORM" --output "$OUT/dex" $(find "$OUT/classes" -name '*.class')
test -s "$OUT/dex/classes.dex"
cp "$OUT/dex/classes.dex" "$OUT/pack/"
(cd "$OUT/pack" && zip -q -9 -r ../base.apk classes.dex lib)
mkdir -p "$(dirname "$APK")"
"$TOOLS/zipalign" -f -p 4 "$OUT/base.apk" "$APK"
rm -rf "$OUT"
ls -la "$APK"
