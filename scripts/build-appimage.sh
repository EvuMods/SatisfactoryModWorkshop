#!/usr/bin/env bash
# Builds the Linux AppImage into target/release/bundle/appimage/.
set -euo pipefail
cd "$(dirname "$0")/.."
pnpm install --frozen-lockfile
# linuxdeploy's bundled strip is too old for binaries from current toolchains (Arch and friends).
export NO_STRIP=1
# Needed when the build machine has no FUSE (containers); harmless elsewhere.
export APPIMAGE_EXTRACT_AND_RUN=1
# Third-party notices go into the bundle when cargo-about is installed (release builds in CI
# always have them, plus the licences of the bundled system libraries).
if command -v cargo-about >/dev/null; then
  ./scripts/licenses.sh
  set -- --config src-tauri/tauri.release.conf.json "$@"
else
  echo "cargo-about not found: building without the third-party notices (not for redistribution)" >&2
fi
pnpm tauri build --bundles appimage "$@"
ls -lh target/release/bundle/appimage/*.AppImage
