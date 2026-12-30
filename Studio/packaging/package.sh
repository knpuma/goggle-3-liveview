#!/bin/zsh
# Package four release executables without changing already published builds.
set -euo pipefail
cd "${0:A:h:h:h}"
target="${CARGO_TARGET_DIR:-$PWD/work/studio/target}"
destination="${1:-$PWD/work/studio/packages}"
destination="${destination:a}"
if [[ -e "$destination" || -L "$destination" ]]; then
    echo "Output already exists. Supply a new destination directory." >&2
    exit 1
fi
mkdir -p "${destination:h}"
stage="$(mktemp -d "${destination:h}/.fpv-packages.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT
out="$stage/files"
mkdir -p "$out" "$stage/mac"
app="$stage/mac/FPV Studio.app"
bin="$app/Contents/MacOS"
resources="$app/Contents/Resources"
licenses="$resources/Licenses"
mkdir -p "$bin" "$licenses"
cp AppInfo.plist "$app/Contents/Info.plist"
plutil -replace CFBundleShortVersionString -string 0.8.5 "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string 18 "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
[[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" == org.goggles3mac.app ]]
[[ "$(plutil -extract CFBundleExecutable raw "$app/Contents/Info.plist")" == FPVStudio ]]
cp assets/FPVStudio.icns "$resources/AppIcon.icns"
cp Studio/GUIA.md Studio/GUIDE.md "$stage/mac/"
cp Studio/GUIA.md Studio/GUIDE.md "$resources/"
cp Studio/packaging/THIRD_PARTY_NOTICES.md third_party/ffmpeg/COPYING.LGPLv2.1 "$licenses/"
python3 Studio/packaging/notices.py "$licenses" aarch64-apple-darwin x86_64-apple-darwin
lipo -create "$target/aarch64-apple-darwin/release/fpv-studio" \
    "$target/x86_64-apple-darwin/release/fpv-studio" -output "$bin/FPVStudio"
lipo -create third_party/ffmpeg/ffmpeg third_party/ffmpeg/ffmpeg-intel -output "$bin/ffmpeg"
for tool in "$bin/FPVStudio" "$bin/ffmpeg"; do
    archs="$(lipo -archs "$tool")"
    [[ "$archs" == *arm64* && "$archs" == *x86_64* ]]
    if otool -L "$tool" | grep -E '^([[:space:]]+)(/Users/|/opt/|/usr/local/|@rpath/libswift)'; then
        echo "Non-system dependency in ${tool:t}" >&2
        exit 1
    fi
    if LC_ALL=C grep -aFq "$HOME/" "$tool"; then
        echo "Local path in ${tool:t}. Rebuild with --remap-path-prefix." >&2
        exit 1
    fi
done
codesign --force --sign - "$bin/ffmpeg"
zsh scripts/include-simview.sh "$app"
helper="$app/Contents/Helpers/DJI Goggles 3 SimView.app"
codesign --verify --strict "$helper"
# Remove absolute build paths from the helper's debug symbols only.
setup="$helper/Contents/MacOS/SimView"
code_hash() { otool -s __TEXT __text "$1" | tail -n +3 | shasum -a 256; }
before="$(code_hash "$setup")"
strip -S "$setup"
[[ "$(code_hash "$setup")" == "$before" ]]
codesign --force --sign - "$helper"
codesign --verify --strict "$helper"
codesign --force --sign - "$app"
codesign --verify --deep --strict --all-architectures "$app"
if LC_ALL=C grep -raFq "$HOME/" "$app"; then
    echo "Local build path found in the app bundle." >&2
    exit 1
fi
ln -s /Applications "$stage/mac/Applications"
dmg="$out/FPV-Studio-Mac-Universal.dmg"
hdiutil create -quiet -volname 'FPV Studio' -srcfolder "$stage/mac" -format UDZO "$dmg"
hdiutil verify -quiet "$dmg"
mv "$app" "$out/"
for arch in x64 arm64; do
    if [[ "$arch" == x64 ]]; then
        triple=x86_64-pc-windows-gnullvm
        format=COFF-x86-64
    else
        triple=aarch64-pc-windows-gnullvm
        format=COFF-ARM64
    fi
    name="FPV-Studio-Windows-$arch"
    dir="$stage/$name"
    mkdir -p "$dir/Licenses"
    cp "$target/$triple/release/fpv-studio.exe" "$dir/FPV Studio.exe"
    cp "Windows/third_party/ffmpeg-$arch/ffmpeg.exe" "$dir/ffmpeg.exe"
    cp "Windows/third_party/ffmpeg-$arch/COPYING.LGPLv2.1" "$dir/Licenses/"
    cp LICENSE LICENSE-MIT-legacy.txt LICENSING.md Studio/packaging/THIRD_PARTY_NOTICES.md "$dir/"
    cp Windows/scripts/Prepare-MultiUsb.ps1 "$dir/"
    cp Studio/GUIA.md Studio/GUIDE.md "$dir/"
    python3 Studio/packaging/notices.py "$dir/Licenses" "$triple"
    for exe in "$dir/FPV Studio.exe" "$dir/ffmpeg.exe"; do
        llvm-readobj --coff-imports "$exe" > "$stage/imports.txt"
        grep -Fq "Format: $format" "$stage/imports.txt"
        if grep -Ei 'Name: .*(mscoree|coreclr|hostfxr|libunwind|libc\+\+|libwinpthread).*\.dll' "$stage/imports.txt"; then
            echo "Unexpected Windows runtime dependency in ${exe:t}" >&2
            exit 1
        fi
        if LC_ALL=C grep -aFq "$HOME/" "$exe"; then
            echo "Local path in ${exe:t}. Rebuild with --remap-path-prefix." >&2
            exit 1
        fi
    done
    llvm-readobj --coff-resources "$dir/FPV Studio.exe" > "$stage/resources.txt"
    grep -Fq 'Type: GROUP_ICON' "$stage/resources.txt"
    grep -Fq 'Type: VERSIONINFO' "$stage/resources.txt"
    (cd "$stage" && COPYFILE_DISABLE=1 zip -q -X -r "$out/$name.zip" "$name")
    unzip -tq "$out/$name.zip"
done
(cd "$out" && shasum -a 256 *.zip *.dmg > SHA256SUMS.txt && shasum -a 256 -c SHA256SUMS.txt)
mv "$out" "$destination"
echo "Verified packages in $destination"
