#!/bin/zsh
set -euo pipefail
cd "$(dirname "$0")/.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
# The synthetic decoder is available only in the debug app. Use the same
# optimized Rust object as the shipping build.
tiles="mac-$(uname -m)"
zsh scripts/build-tiles.sh "$tiles"
test_flags=(-c debug -Xswiftc -DFPV_RUST -Xlinker "$PWD/work/tiles/$tiles/tiles.o" --no-parallel)
for n in 1 2 3 4; do
  ffmpeg -v error -f lavfi -i "testsrc2=size=1920x1080:rate=30" -vf "hue=h=$((n * 70))" \
    -t 5 -c:v libx264 -preset veryfast -tune zerolatency -b:v 12M -maxrate 13M -bufsize 12M \
    -g 30 -f h264 "$tmp/channel-$n.h264"
done
LIVEVIEW_TEST_DIR="$tmp" STUDIO_MOSAIC_TEST=1 swift test "${test_flags[@]}" --filter measureFullHDMosaic
mkdir "$tmp/pal"
LIVEVIEW_TEST_DIR="$tmp/pal" STUDIO_PAL_TEST=1 swift test "${test_flags[@]}" --skip-build --filter measureFourPALInputs
python3 - "$tmp" <<'PY'
import json
from pathlib import Path
import subprocess
import sys

files = sorted(Path(sys.argv[1]).glob('*.mp4'))
assert len(files) == 6 and len([p for p in files if p.name.startswith('MOSAIC')]) == 2
analog = sorted((Path(sys.argv[1]) / 'pal').glob('*.mp4'))
assert len(analog) == 5 and len([p for p in analog if p.name.startswith('MOSAIC')]) == 1
for path in files + analog:
    info = subprocess.check_output(['ffprobe', '-v', 'error', '-select_streams', 'v:0',
                                    '-show_entries', 'stream=codec_name,width,height,nb_frames,duration',
                                    '-of', 'json', path])
    track = json.loads(info)['streams'][0]
    assert (track['width'], track['height'], track['codec_name']) == (1920, 1080, 'h264')
    duration = float(track['duration'])
    fps = int(track['nb_frames']) / duration
    print(f'{path.name}: {duration:.1f} s, {fps:.2f} FPS')
    assert duration > 10 and fps > 0
PY
