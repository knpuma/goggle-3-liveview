#!/bin/zsh
set -euo pipefail

project_root="${0:A:h:h}"
app_path="$project_root/outputs/FPV Studio.app"

cd "$project_root"
tiles="mac-$(uname -m)"
zsh scripts/build-tiles.sh "$tiles"
build_flags=(-Xswiftc -file-prefix-map -Xswiftc "$project_root=/src" -Xcc "-ffile-prefix-map=$project_root=/src")
swift build -c release --product Goggles3Mac -Xswiftc -DFPV_RUST -Xlinker "$PWD/work/tiles/$tiles/tiles.o" "${build_flags[@]}"
swift build -c release --product goggles-rndis-probe "${build_flags[@]}"
if [[ ! -x "$project_root/third_party/ffmpeg/ffmpeg" ]]; then
  zsh "$project_root/scripts/build-decoder.sh"
fi
mkdir -p "$app_path/Contents/MacOS"
mkdir -p "$app_path/Contents/Resources/Licenses"
cp ".build/release/Goggles3Mac" "$app_path/Contents/MacOS/FPVStudio"
cp ".build/release/goggles-rndis-probe" "$app_path/Contents/MacOS/goggles-rndis-probe"
cp "third_party/ffmpeg/ffmpeg" "$app_path/Contents/MacOS/g3-decoder"
cp "third_party/ffmpeg/COPYING.LGPLv2.1" "$app_path/Contents/Resources/Licenses/FFmpeg-LGPL-2.1.txt"
cp "THIRD_PARTY_NOTICES.md" "LICENSE" "LICENSE-MIT-legacy.txt" "LICENSING.md" "$app_path/Contents/Resources/Licenses/"
cp "assets/FPVStudio.icns" "$app_path/Contents/Resources/AppIcon.icns"
cp "assets/Modes.png" "$app_path/Contents/Resources/Modes.png"
cp docs/assets/{studio,live,multi,sim}-icon.webp "$app_path/Contents/Resources/"
cp "AppInfo.plist" "$app_path/Contents/Info.plist"
strip -S "$app_path/Contents/MacOS/FPVStudio" "$app_path/Contents/MacOS/goggles-rndis-probe"
codesign --force --sign - "$app_path/Contents/MacOS/goggles-rndis-probe"
codesign --force --sign - "$app_path/Contents/MacOS/g3-decoder"
zsh scripts/include-simview.sh "$app_path"
codesign --force --sign - "$app_path"
echo "App created: $app_path"
