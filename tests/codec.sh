#!/bin/bash
# Tries the converter of the app with different options on the connected phone.
app=io.github.t4fs.rustflix
dir=$(adb shell pm path $app | tr -d '\r' | sed 's/^package://; s/base.apk$//')
F=$(adb shell "ls $dir/lib/*/libffmpeg.so" | tr -d '\r' | head -1)
hard='/sdcard/Movies/Rustflix\ Films/Hard\ Case\ \(2024\).mkv'
L=$(dirname "$F"); echo "$F"
try() {
  echo "--- $1"; shift
  timeout 70 adb shell "cd /data/local/tmp && rm -rf o && mkdir o && export LD_LIBRARY_PATH=$L; time timeout -s 9 45 $F -nostdin -hide_banner -y -loglevel info -stats_period 9 $* < /dev/null 2>&1; ls -la o | tail -5" | tr '\r' '\n' | grep -vE "^ *(Metadata|encoder|title|DURATION|handler|vendor|Stream mapping)|^$" | tail -14 | cut -c1-230
}
enc="-c:v h264_mediacodec -b:v 4M"
scale="scale=1280:720,format=nv12"
try "speed test" "-f lavfi -i testsrc2=s=1920x1080:r=30:d=2 -pix_fmt nv12 $enc -f null -"
try "only decoding" "-t 10 -i $hard -map 0:V:0 -f null -"
try "file, picture only" "-t 10 -i $hard -map 0:V:0 -vf $scale $enc -g 96 -f null -"
try "with vbr" "-t 10 -i $hard -map 0:V:0 -vf $scale $enc -bitrate_mode vbr -g 96 -f null -"
try "with forced keyframes" "-t 10 -i $hard -map 0:V:0 -vf $scale $enc -g 96 -force_key_frames 'expr:gte(t,n_forced*4)' -f null -"
try "to segments" "-t 10 -i $hard -map 0:V:0 -vf $scale $enc -bitrate_mode vbr -g 96 -f hls -hls_time 4 -hls_list_size 0 -hls_flags independent_segments+temp_file -hls_segment_filename o/s%d.ts o/m.m3u8"
try "with sound to segments" "-t 10 -i $hard -map 0:V:0 -map 0:a:0 -vf $scale $enc -bitrate_mode vbr -g 96 -c:a aac -ac 2 -ar 48000 -b:a 128k -f hls -hls_time 4 -hls_list_size 0 -hls_flags independent_segments+temp_file -hls_segment_filename o/s%d.ts o/m.m3u8"
adb shell "cat /data/local/tmp/o/m.m3u8" | head -20
