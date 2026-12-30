# FPV Studio

Copyright © 2026 FPV Studio and Goggle 3 LiveView contributors.

SPDX-License-Identifier: AGPL-3.0-only

FPV Studio for macOS and Windows and its new source code are free software. You can redistribute and modify the covered work under version 3 of the GNU Affero General Public License, as published by the Free Software Foundation. It comes without warranty, including any implied warranty of merchantability or fitness for a particular purpose. See LICENSE for the full terms.

The changes of 13 December 2026 combine LiveView and Multi, add recording, timing and update features and integrate the separate SimView application on Apple Silicon. The 14 December 2026 update separates single-feed and race controls on both platforms. Version 0.7.1 adds external video inputs, Walksnail Goggles X over Wi-Fi and selectable pilot name overlays to Multi. Version 0.7.2 adds assignment of multiple Walksnail video endpoints through a preconfigured router. Version 0.7.3 optimizes four-channel video processing and mosaic recording. Version 0.7.4 adds native Rust mosaic processing, H.264 hardware decoding and video buffer reuse. Version 0.8.0 implements the desktop application and the Apple Silicon SimView sender in Rust.

## Earlier works

- Pre-existing MIT portions from Goggle 3 LiveView and Multi retain their original copyright and permission notice in LICENSE-MIT-legacy.txt. Previously distributed MIT releases, the standalone Multi tree and the existing Linux preview retain their original terms. The new unified application as a whole is covered by AGPL-3.0-only.
- The SimView 0.3.3 receiver setup helper is a separate program with its own license and notices. Version 0.8.0 strips debug symbols and signs the bundled copy locally. Other separately distributed programs and runtimes retain their own terms. See THIRD_PARTY_NOTICES.md and the bundled license files.

## Source and redistribution

Provide the complete corresponding source of the exact build, including build scripts and modifications, alongside the binaries at no extra charge. Preserve the license and notices. If your modified version supports remote interaction over a network, prominently offer those users access to its corresponding source as described in section 13. Commercial use is permitted under the license.

Project repository and releases: https://github.com/knpuma/goggle-3-liveview
