#!/usr/bin/env bash
# Cross-builds the Windows installer (NSIS) from Linux into
# target/x86_64-pc-windows-msvc/release/bundle/nsis/. Tauri marks this path as experimental.
# Needs: rustup target add x86_64-pc-windows-msvc, cargo install cargo-xwin, and the
# packages nsis, lld and llvm.
set -euo pipefail
cd "$(dirname "$0")/.."
for tool in cargo-about cargo-xwin makensis lld-link llvm-rc; do
  command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 1; }
done
rustup target list --installed | grep -q x86_64-pc-windows-msvc || rustup target add x86_64-pc-windows-msvc
pnpm install --frozen-lockfile
./scripts/licenses.sh
pnpm tauri build --config src-tauri/tauri.release.conf.json --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis "$@"
ls -lh target/x86_64-pc-windows-msvc/release/bundle/nsis/*.exe
