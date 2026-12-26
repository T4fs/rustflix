#!/bin/bash
# Starts a virtual phone and tries the app on it. Usage: tests/phone.sh <api level> <image> <device> <app.apk or its address>
# Made for GitHub's Linux machines, which bring the Android tools along.
set -uo pipefail
api=$1 image=$2 device=$3 apk=$4 out=shots-$1
mkdir -p "$out"
exec > >(tee -a "$out/output.txt") 2>&1
step() { echo "== $* ($(date +%T))"; }

echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm4all.rules > /dev/null
sudo udevadm control --reload-rules && sudo udevadm trigger --name-match=kvm
(sudo apt-get update -q && sudo apt-get install -yq ffmpeg) > /dev/null 2>&1

export PATH=$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/emulator:$ANDROID_HOME/platform-tools:$PATH
# The two tools look for virtual phones in different places unless they are told.
export ANDROID_AVD_HOME=$HOME/.android/avd
mkdir -p "$ANDROID_AVD_HOME"
package="system-images;android-$api;$image;x86_64"
step tools
(yes || true) 2> /dev/null | sdkmanager --install emulator platform-tools "$package" > "$out/sdk.txt" 2>&1 || tail -20 "$out/sdk.txt"
echo no | avdmanager create avd -f -n phone -k "$package" -d "$device" 2>&1 | tail -5
ls "$ANDROID_AVD_HOME"; ls -la /dev/kvm; df -h / | tail -1
step start
emulator -avd phone -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -memory 3072 -cores 4 > "$out/emulator.txt" 2>&1 &
ready=
for _ in $(seq 100); do
  [ "$(timeout 10 adb shell getprop sys.boot_completed 2> /dev/null | tr -d '\r')" = 1 ] && ready=1 && break
  kill -0 $! 2> /dev/null || break
  sleep 3
done
if [ -z "$ready" ]; then
  echo "The virtual phone did not start:"; tail -40 "$out/emulator.txt"; adb devices
  exit 1
fi
adb shell input keyevent 82
step test
case $apk in https:*) curl -sfL -o app.apk "$apk"; apk=app.apk ;; esac
if [ -n "${CODEC:-}" ]; then
  adb install -r -g "$apk" > /dev/null
  ffmpeg -hide_banner -loglevel error -f lavfi -i testsrc2=s=1920x1080:r=24:d=40 -f lavfi -i sine=f=440:d=40 -c:v libx265 -preset ultrafast -pix_fmt yuv420p10le -c:a libopus -ac 6 "Hard Case (2024).mkv" 2> /dev/null
  adb shell "mkdir -p '/sdcard/Movies/Rustflix Films'"; adb push "Hard Case (2024).mkv" "/sdcard/Movies/Rustflix Films/" > /dev/null
  bash tests/codec.sh
  exit
fi
timeout 900 node tests/phone.js "$apk" "$out"
result=$?
adb logcat -d -t 3000 > "$out/logcat.txt" 2> /dev/null
step "end: $result"
exit $result
