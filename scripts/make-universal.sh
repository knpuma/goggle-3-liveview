#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
zsh scripts/make-app.sh
zsh scripts/make-intel-app.sh
name="FPV Studio.app"
stage="$(mktemp -d outputs/universal.XXXXXXXX)"
trap 'rm -rf "$stage"' EXIT
app="$stage/$name"
ditto "outputs/$name" "$app"
for tool in FPVStudio goggles-rndis-probe g3-decoder; do
  file="Contents/MacOS/$tool"
  lipo -create "outputs/$name/$file" "outputs/mac-intel/$name/$file" -output "$app/$file"
  archs="$(lipo -archs "$app/$file")"
  [[ "$archs" == *arm64* && "$archs" == *x86_64* ]] || exit 1
  codesign --force --sign - "$app/$file"
done
codesign --force --sign - "$app"
codesign --verify --strict --deep --all-architectures "$app"
diff -qr "outputs/$name/Contents/Helpers" "$app/Contents/Helpers"
ln -s /Applications "$stage/Applications"
dmg="outputs/FPV-Studio-Mac-Universal.dmg"
hdiutil create -volname "FPV Studio" -srcfolder "$stage" -format UDZO -ov "$dmg"
hdiutil verify "$dmg"
shasum -a 256 "$dmg"
