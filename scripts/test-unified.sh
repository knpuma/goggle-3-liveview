#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
mkdir -p work outputs
qa="$(mktemp -d "$PWD/work/qa.XXXXXXXX")"
for i in 1 2 3 4; do
  ffmpeg -v error -f lavfi -i "testsrc2=size=480x270:rate=30" -vf "hue=h=$((i * 70))" \
    -t 2 -c:v libx264 -preset ultrafast -g 30 -f h264 "$qa/channel-$i.h264"
done
LIVEVIEW_TEST_DIR="$qa" LIVEVIEW_PREVIEW_DIR="$PWD/outputs" swift test
for video in "$qa"/*.mp4; do
  ffprobe -v error -select_streams v -show_entries stream=codec_name,width,height,nb_frames,duration -of csv=p=0 "$video"
done
echo "QA files: $qa"
