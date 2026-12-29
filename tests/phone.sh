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

# A fresh phone each time, as if it had just been unpacked.
start() {
  emulator -avd phone -wipe-data -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -memory 3072 -cores 4 > "$out/emulator.txt" 2>&1 &
  phone=$!
  for _ in $(seq 100); do
    [ "$(timeout 10 adb shell getprop sys.boot_completed 2> /dev/null | tr -d '\r')" = 1 ] && adb shell input keyevent 82 && return 0
    running || break
    sleep 3
  done
  echo "The virtual phone did not start:"; tail -40 "$out/emulator.txt"; adb devices
  return 1
}
running() { kill -0 "$phone" 2> /dev/null; }

case $apk in https:*) curl -sfL -o app.apk "$apk"; apk=app.apk ;; esac
for try in 1 2 3 4 5 6; do
  step "start $try"
  start || exit 1
  step "test $try"
  timeout 900 node tests/phone.js "$apk" "$out"
  result=$?
  [ $result = 0 ] && break
  # In every second run the emulator itself crashes when one video follows another, with or without its own decoder.
  # That says nothing about the app, so a new phone gets a try.
  # As long as the phone is running, a problem is a problem.
  sleep 2
  if running; then timeout 400 bash tests/codec.sh; break; fi
  echo "The virtual phone itself has crashed."
  adb kill-server; rm -rf "$ANDROID_AVD_HOME"/phone.avd/*.lock; sleep 3
done
timeout 30 adb logcat -d -t 3000 > "$out/logcat.txt" 2> /dev/null
step "end: $result"
exit $result
