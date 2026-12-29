#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
architecture="${1:-x64}"
[[ "$architecture" == x64 || "$architecture" == arm64 ]] || exit 1
export DOTNET_CLI_TELEMETRY_OPTOUT=1
dotnet_command="${GOGGLES_DOTNET:-$PWD/work/microsoft-dotnet/dotnet}"
mkdir -p outputs work
stage="$(mktemp -d "$PWD/work/win.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT
zsh scripts/build-tiles.sh "win-$architecture"
base="FPV-Studio-Windows-$architecture"
output="$stage/$base"
"$dotnet_command" publish Windows/Goggles3.Windows -c Release -r "win-$architecture" --self-contained true \
  -p:PublishSingleFile=false -p:DebugType=None -o "$output"
version="$(sed -n 's|.*<RuntimeFrameworkVersion>\(.*\)</RuntimeFrameworkVersion>.*|\1|p' Windows/Studio.props)"
mkdir -p "$output/Licenses"
cp "work/tiles/win-$architecture/StudioPixels.dll" "$output/"
cp "Windows/third_party/ffmpeg-$architecture/ffmpeg.exe" "$output/"
cp "Windows/third_party/ffmpeg-$architecture/COPYING.LGPLv2.1" "$output/Licenses/"
cp LICENSE LICENSE-MIT-legacy.txt LICENSING.md Windows/README.md Windows/LEEME.md "$output/"
cp Windows/Multi-NOTICES.md "$output/THIRD_PARTY_NOTICES.md"
runtime_root="${NUGET_PACKAGES:-$HOME/.nuget/packages}"
cp "$runtime_root/microsoft.netcore.app.runtime.win-$architecture/$version/LICENSE.TXT" "$output/Licenses/DotNET-LICENSE.txt"
cp "$runtime_root/microsoft.netcore.app.runtime.win-$architecture/$version/THIRD-PARTY-NOTICES.TXT" "$output/Licenses/DotNET-THIRD-PARTY-NOTICES.txt"
cp "$runtime_root/microsoft.windowsdesktop.app.runtime.win-$architecture/$version/LICENSE" "$output/Licenses/WPF-LICENSE.txt"
[[ -s "$output/FPV Studio.exe" && -s "$output/Prepare-MultiUsb.ps1" && -s "$output/FPV Studio.dll" ]]
(cd "$stage" && COPYFILE_DISABLE=1 zip -q -X -r "$base.zip" "$base")
unzip -tq "$stage/$base.zip"
mv "$stage/$base.zip" outputs/
shasum -a 256 "outputs/$base.zip"
