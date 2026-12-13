#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
mkdir -p work
scratch="$(mktemp -d work/icons.XXXXXXXX)"
trap 'rm -rf "$scratch"' EXIT
for name in FPVStudio Multi; do
  folder="$scratch/$name.iconset"
  mkdir "$folder"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "assets/$name.png" --out "$folder/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size*2))" "$((size*2))" "assets/$name.png" --out "$folder/icon_${size}x${size}@2x.png" >/dev/null
  done
  dest="assets/FPVStudio.icns"
  if [[ "$name" == Multi ]]; then dest="Multi/assets/AppIcon.icns"; fi
  iconutil -c icns "$folder" -o "$dest"
done

# Windows accepts PNG-compressed icon entries. Pack all sizes from the same artwork.
python3 - "$scratch/FPVStudio.iconset" <<'PY'
import pathlib, struct, sys
sizes = (16, 32, 128, 256)
folder = pathlib.Path(sys.argv[1])
images = [(folder / f'icon_{side}x{side}.png').read_bytes() for side in sizes]
offset = 6 + 16 * len(images)
with open("assets/FPVStudio.ico", "wb") as icon:
    icon.write(struct.pack("<HHH", 0, 1, len(images)))
    for size, data in zip(sizes, images):
        icon.write(struct.pack("<4BHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset))
        offset += len(data)
    for data in images:
        icon.write(data)
PY
